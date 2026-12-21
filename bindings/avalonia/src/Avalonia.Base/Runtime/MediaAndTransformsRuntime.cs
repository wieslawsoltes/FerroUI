#nullable enable
using System;
using System.Buffers.Text;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using Avalonia.Media;
using Avalonia.Media.Immutable;
using Avalonia.Media.TextFormatting;
using Avalonia.Platform;
using Avalonia.Rendering;
using FerroUI.Avalonia.Interop;

namespace Avalonia
{
    public readonly partial struct RelativePoint
    {
        public static readonly RelativePoint TopLeft = new(0, 0, RelativeUnit.Relative);
        public static readonly RelativePoint Center = new(0.5, 0.5, RelativeUnit.Relative);
        public static readonly RelativePoint BottomRight = new(1, 1, RelativeUnit.Relative);

        private readonly Point _point;
        private readonly RelativeUnit _unit;

        public RelativePoint(Point point, RelativeUnit unit)
        {
            _point = point;
            _unit = unit;
        }

        public RelativePoint(double x, double y, RelativeUnit unit)
        {
            _point = new Point(x, y);
            _unit = unit;
        }

        public Point Point => _point;
        public RelativeUnit Unit => _unit;

        public Point ToPixels(Size size) => _unit == RelativeUnit.Absolute
            ? _point
            : new Point(_point.X * size.Width, _point.Y * size.Height);

        public Point ToPixels(Rect rect) => _unit == RelativeUnit.Absolute
            ? _point
            : new Point(rect.X + _point.X * rect.Width, rect.Y + _point.Y * rect.Height);

        public static RelativePoint Parse(string s)
        {
            var parts = s.Split(new[] { ',', ' ' }, StringSplitOptions.RemoveEmptyEntries);
            if (parts.Length != 2) throw new FormatException($"Invalid RelativePoint: '{s}'");
            bool rel = parts[0].EndsWith('%') || parts[1].EndsWith('%');
            double ParseCoord(string p) => p.EndsWith('%')
                ? double.Parse(p[..^1], CultureInfo.InvariantCulture) / 100.0
                : double.Parse(p, CultureInfo.InvariantCulture);
            return new RelativePoint(ParseCoord(parts[0]), ParseCoord(parts[1]), rel ? RelativeUnit.Relative : RelativeUnit.Absolute);
        }

        public bool Equals(RelativePoint p) => _point.Equals(p._point) && _unit == p._unit;
        public override bool Equals(object? obj) => obj is RelativePoint rp && Equals(rp);
        public override int GetHashCode() => HashCode.Combine(_point, _unit);
        public override string ToString() => _unit == RelativeUnit.Relative
            ? string.Format(CultureInfo.InvariantCulture, "{0}%, {1}%", _point.X * 100.0, _point.Y * 100.0)
            : _point.ToString();
        public static bool operator ==(RelativePoint left, RelativePoint right) => left.Equals(right);
        public static bool operator !=(RelativePoint left, RelativePoint right) => !left.Equals(right);
    }

    public partial struct RoundedRect
    {
        private readonly Rect _rect;
        private readonly Vector _tl, _tr, _br, _bl;

        public RoundedRect(Rect rect) : this(rect, default(Vector), default(Vector), default(Vector), default(Vector)) { }
        public RoundedRect(Rect rect, Vector radii) : this(rect, radii, radii, radii, radii) { }
        public RoundedRect(Rect rect, double radius) : this(rect, new Vector(radius, radius)) { }
        public RoundedRect(in Rect bounds, in CornerRadius radius)
            : this(bounds, new Vector(radius.TopLeft, radius.TopLeft), new Vector(radius.TopRight, radius.TopRight),
                   new Vector(radius.BottomRight, radius.BottomRight), new Vector(radius.BottomLeft, radius.BottomLeft)) { }
        public RoundedRect(Rect rect, double radiusX, double radiusY) : this(rect, new Vector(radiusX, radiusY)) { }
        public RoundedRect(Rect rect, double radiusTopLeft, double radiusTopRight, double radiusBottomRight, double radiusBottomLeft)
            : this(rect, new Vector(radiusTopLeft, radiusTopLeft), new Vector(radiusTopRight, radiusTopRight),
                   new Vector(radiusBottomRight, radiusBottomRight), new Vector(radiusBottomLeft, radiusBottomLeft)) { }
        public RoundedRect(Rect rect, Vector radiiTopLeft, Vector radiiTopRight, Vector radiiBottomRight, Vector radiiBottomLeft)
        {
            _rect = rect;
            _tl = radiiTopLeft;
            _tr = radiiTopRight;
            _br = radiiBottomRight;
            _bl = radiiBottomLeft;
        }

        public Rect Rect => _rect;
        public Vector RadiiTopLeft => _tl;
        public Vector RadiiTopRight => _tr;
        public Vector RadiiBottomRight => _br;
        public Vector RadiiBottomLeft => _bl;
        public bool IsRounded => _tl != default || _tr != default || _br != default || _bl != default;
        public bool IsUniform => _tl == _tr && _tl == _br && _tl == _bl;

        private static bool IsOutsideCorner(double dx, double dy, double radius)
            => dx < 0 && dy < 0 && (dx * dx + dy * dy > radius * radius);

        public bool ContainsExclusive(Point p)
        {
            if (!_rect.ContainsExclusive(p))
                return false;

            double scaleFactor = 1.0;
            if (_rect.Width > 0)
            {
                double radiiWidth = Math.Max(_tl.X + _tr.X, _bl.X + _br.X);
                if (radiiWidth > _rect.Width)
                    scaleFactor = Math.Min(scaleFactor, _rect.Width / radiiWidth);
            }
            if (_rect.Height > 0)
            {
                double radiiHeight = Math.Max(_tl.Y + _bl.Y, _tr.Y + _br.Y);
                if (radiiHeight > _rect.Height)
                    scaleFactor = Math.Min(scaleFactor, _rect.Height / radiiHeight);
            }

            p = new Point(p.X - _rect.X, p.Y - _rect.Y);

            double radius = Math.Min(_tl.X, _tl.Y) * scaleFactor;
            if (IsOutsideCorner(p.X - radius, p.Y - radius, radius)) return false;

            radius = Math.Min(_tr.X, _tr.Y) * scaleFactor;
            if (IsOutsideCorner(_rect.Width - radius - p.X, p.Y - radius, radius)) return false;

            radius = Math.Min(_br.X, _br.Y) * scaleFactor;
            if (IsOutsideCorner(_rect.Width - radius - p.X, _rect.Height - radius - p.Y, radius)) return false;

            radius = Math.Min(_bl.X, _bl.Y) * scaleFactor;
            if (IsOutsideCorner(p.X - radius, _rect.Height - radius - p.Y, radius)) return false;

            return true;
        }
        public RoundedRect Deflate(double dx, double dy) => new(
            _rect.Deflate(new Thickness(dx, dy)),
            new Vector(Math.Max(0, _tl.X - dx), Math.Max(0, _tl.Y - dy)),
            new Vector(Math.Max(0, _tr.X - dx), Math.Max(0, _tr.Y - dy)),
            new Vector(Math.Max(0, _br.X - dx), Math.Max(0, _br.Y - dy)),
            new Vector(Math.Max(0, _bl.X - dx), Math.Max(0, _bl.Y - dy)));
        public RoundedRect Inflate(double dx, double dy) => new(
            _rect.Inflate(new Thickness(dx, dy)),
            new Vector(Math.Max(0, _tl.X + dx), Math.Max(0, _tl.Y + dy)),
            new Vector(Math.Max(0, _tr.X + dx), Math.Max(0, _tr.Y + dy)),
            new Vector(Math.Max(0, _br.X + dx), Math.Max(0, _br.Y + dy)),
            new Vector(Math.Max(0, _bl.X + dx), Math.Max(0, _bl.Y + dy)));

        public bool Equals(RoundedRect other) => _rect.Equals(other._rect) && _tl == other._tl && _tr == other._tr && _br == other._br && _bl == other._bl;
        public override bool Equals(object? obj) => obj is RoundedRect r && Equals(r);
        public override int GetHashCode() => HashCode.Combine(_rect, _tl, _tr, _br, _bl);
        public static bool operator ==(RoundedRect left, RoundedRect right) => left.Equals(right);
        public static bool operator !=(RoundedRect left, RoundedRect right) => !left.Equals(right);
        public static implicit operator RoundedRect(Rect r) => new(r);
    }

    public partial class VisualTreeAttachmentEventArgs
    {
        private readonly Visual? _attachmentPoint;
        private readonly IPresentationSource? _presentationSource;
        private Visual? _rootVisual;

        public VisualTreeAttachmentEventArgs(Visual attachmentPoint, IPresentationSource? presentationSource)
        {
            _attachmentPoint = attachmentPoint;
            _presentationSource = presentationSource;
            _rootVisual = attachmentPoint;
        }

        internal VisualTreeAttachmentEventArgs(Visual attachmentPoint, Visual? rootVisual)
        {
            _attachmentPoint = attachmentPoint;
            _rootVisual = rootVisual ?? attachmentPoint;
        }

        public Visual AttachmentPoint => _attachmentPoint!;
        public Visual Parent => _attachmentPoint!;
        public IPresentationSource PresentationSource => _presentationSource!;
        public Visual Root => _rootVisual ?? _attachmentPoint!;
        public Visual RootVisual { get => _rootVisual!; set => _rootVisual = value; }
    }
}

namespace Avalonia.Platform
{
    public partial struct PixelFormat
    {
        internal readonly byte _id;
        private readonly int _bpp;

        internal PixelFormat(byte id, int bpp)
        {
            _id = id;
            _bpp = bpp;
        }

        public static PixelFormat Rgb565 { get; } = new(1, 16);
        public static PixelFormat Rgba8888 { get; } = new(2, 32);
        public static PixelFormat Bgra8888 { get; } = new(3, 32);
        public static PixelFormat Rgb32 { get; } = new(4, 32);

        public int BitsPerPixel => _bpp == 0 ? 32 : _bpp;

        public bool Equals(PixelFormat other) => _id == other._id;
        public override bool Equals(object? obj) => obj is PixelFormat pf && Equals(pf);
        public override int GetHashCode() => _id;
        public override string ToString() => _id switch
        {
            1 => "Rgb565",
            2 => "Rgba8888",
            3 => "Bgra8888",
            4 => "Rgb32",
            5 => "Bgr24",
            6 => "Bgr32",
            7 => "Bgr555",
            8 => "Bgr565",
            9 => "BlackWhite",
            10 => "Gray2",
            11 => "Gray4",
            12 => "Gray8",
            13 => "Gray16",
            14 => "Gray32Float",
            15 => "Rgb24",
            16 => "Rgba64",
            _ => "Rgba8888",
        };
        public static bool operator ==(PixelFormat left, PixelFormat right) => left.Equals(right);
        public static bool operator !=(PixelFormat left, PixelFormat right) => !left.Equals(right);
    }

    public static partial class PixelFormats
    {
        public static PixelFormat Rgb565 => PixelFormat.Rgb565;
        public static PixelFormat Rgba8888 => PixelFormat.Rgba8888;
        public static PixelFormat Bgra8888 => PixelFormat.Bgra8888;
        public static PixelFormat Rgb32 => PixelFormat.Rgb32;
        public static PixelFormat Bgr24 { get; } = new(5, 24);
        public static PixelFormat Bgr32 { get; } = new(6, 32);
        public static PixelFormat Bgr555 { get; } = new(7, 16);
        public static PixelFormat Bgr565 { get; } = new(8, 16);
        public static PixelFormat BlackWhite { get; } = new(9, 1);
        public static PixelFormat Gray2 { get; } = new(10, 2);
        public static PixelFormat Gray4 { get; } = new(11, 4);
        public static PixelFormat Gray8 { get; } = new(12, 8);
        public static PixelFormat Gray16 { get; } = new(13, 16);
        public static PixelFormat Gray32Float { get; } = new(14, 32);
        public static PixelFormat Rgb24 { get; } = new(15, 24);
        public static PixelFormat Rgba64 { get; } = new(16, 64);
    }
}

namespace Avalonia.Media
{
    public partial struct BoxShadow
    {
        public double OffsetX { get; set; }
        public double OffsetY { get; set; }
        public double Blur { get; set; }
        public double Spread { get; set; }
        public Color Color { get; set; }
        public bool IsInset { get; set; }

        public bool Equals(in BoxShadow other) =>
            OffsetX.Equals(other.OffsetX) && OffsetY.Equals(other.OffsetY) &&
            Blur.Equals(other.Blur) && Spread.Equals(other.Spread) &&
            Color == other.Color && IsInset == other.IsInset;

        public override bool Equals(object? obj) => obj is BoxShadow bs && Equals(in bs);
        public override int GetHashCode() => HashCode.Combine(OffsetX, OffsetY, Blur, Spread, Color, IsInset);

        public Rect TransformBounds(in Rect rect)
        {
            if (IsInset) return rect;
            double pad = Blur + Spread;
            return new Rect(rect.X + OffsetX - pad, rect.Y + OffsetY - pad, rect.Width + pad * 2, rect.Height + pad * 2);
        }

        public static BoxShadow Parse(string s)
        {
            if (string.IsNullOrWhiteSpace(s))
                throw new FormatException("Invalid BoxShadow string.");
            var parts = SplitOutsideParens(s, ' ');
            var bs = new BoxShadow();
            var nums = new List<double>(4);
            foreach (var p in parts)
            {
                if (p.Equals("inset", StringComparison.OrdinalIgnoreCase)) bs.IsInset = true;
                else if (double.TryParse(p, NumberStyles.Float, CultureInfo.InvariantCulture, out var d)) nums.Add(d);
                else if (Color.TryParse(p, out var c)) bs.Color = c;
                else throw new FormatException($"Invalid BoxShadow token '{p}'.");
            }
            if (nums.Count < 2)
                throw new FormatException($"BoxShadow requires at least OffsetX and OffsetY: '{s}'.");
            bs.OffsetX = nums[0];
            bs.OffsetY = nums[1];
            if (nums.Count > 2) bs.Blur = nums[2];
            if (nums.Count > 3) bs.Spread = nums[3];
            return bs;
        }

        internal static List<string> SplitOutsideParens(string s, char separator)
        {
            var result = new List<string>();
            int depth = 0;
            int start = -1;
            for (int i = 0; i < s.Length; i++)
            {
                char ch = s[i];
                if (ch == '(')
                {
                    if (start < 0) start = i;
                    depth++;
                }
                else if (ch == ')')
                {
                    if (depth > 0) depth--;
                }
                else if (depth == 0 && (separator == ' ' ? char.IsWhiteSpace(ch) : ch == separator))
                {
                    if (start >= 0)
                    {
                        var seg = s.Substring(start, i - start).Trim();
                        if (seg.Length > 0) result.Add(seg);
                        start = -1;
                    }
                }
                else if (!char.IsWhiteSpace(ch) || start >= 0)
                {
                    if (start < 0) start = i;
                }
            }
            if (start >= 0)
            {
                var seg = s.Substring(start).Trim();
                if (seg.Length > 0) result.Add(seg);
            }
            return result;
        }

        public override string ToString()
        {
            if (this == default) return "none";
            var sb = new StringBuilder();
            if (IsInset) sb.Append("inset ");
            sb.AppendFormat(CultureInfo.InvariantCulture, "{0} {1} ", OffsetX, OffsetY);
            if (Blur != 0.0 || Spread != 0.0)
                sb.AppendFormat(CultureInfo.InvariantCulture, "{0} ", Blur);
            if (Spread != 0.0)
                sb.AppendFormat(CultureInfo.InvariantCulture, "{0} ", Spread);
            if (Colors.TryGetName(Color, out var colorName))
                sb.Append(colorName.ToLowerInvariant());
            else
                sb.AppendFormat(CultureInfo.InvariantCulture, "#{0:X2}{1:X2}{2:X2}{3:X2}", Color.A, Color.R, Color.G, Color.B);
            return sb.ToString();
        }

        public static bool operator ==(BoxShadow left, BoxShadow right) => left.Equals(in right);
        public static bool operator !=(BoxShadow left, BoxShadow right) => !left.Equals(in right);
    }

    public partial struct BoxShadows
    {
        private readonly BoxShadow _first;
        private readonly BoxShadow[]? _rest;
        private readonly bool _hasFirst;

        public BoxShadows(BoxShadow shadow)
        {
            _first = shadow;
            _rest = null;
            _hasFirst = true;
        }

        public BoxShadows(BoxShadow first, BoxShadow[] rest)
        {
            _first = first;
            _rest = rest;
            _hasFirst = true;
        }

        public int Count => !_hasFirst ? 0 : 1 + (_rest?.Length ?? 0);

        public bool HasInsetShadows
        {
            get
            {
                if (!_hasFirst) return false;
                if (_first.IsInset) return true;
                if (_rest != null)
                    foreach (var s in _rest) if (s.IsInset) return true;
                return false;
            }
        }

        public BoxShadow this[int index]
        {
            get
            {
                if (!_hasFirst || index < 0 || index >= Count) throw new IndexOutOfRangeException();
                return index == 0 ? _first : _rest![index - 1];
            }
        }

        public partial struct BoxShadowsEnumerator
        {
            private readonly BoxShadows _shadows;
            private int _index;

            public BoxShadowsEnumerator(BoxShadows shadows)
            {
                _shadows = shadows;
                _index = -1;
            }

            public BoxShadow Current => _shadows[_index];
            public bool MoveNext() => ++_index < _shadows.Count;
        }

        public BoxShadowsEnumerator GetEnumerator() => new(this);

        public Rect TransformBounds(in Rect rect)
        {
            if (Count == 0) return rect;
            var res = rect;
            for (int i = 0; i < Count; i++)
                res = res.Union(this[i].TransformBounds(in rect));
            return res;
        }

        public static BoxShadows Parse(string s)
        {
            if (string.IsNullOrWhiteSpace(s) || s.Trim().Equals("none", StringComparison.OrdinalIgnoreCase))
                return default;
            var parts = BoxShadow.SplitOutsideParens(s, ',');
            if (parts.Count == 0) return default;
            if (parts.Count == 1) return new BoxShadows(BoxShadow.Parse(parts[0]));
            var first = BoxShadow.Parse(parts[0]);
            var rest = new BoxShadow[parts.Count - 1];
            for (int i = 1; i < parts.Count; i++) rest[i - 1] = BoxShadow.Parse(parts[i]);
            return new BoxShadows(first, rest);
        }

        public bool Equals(BoxShadows other)
        {
            if (Count != other.Count) return false;
            for (int i = 0; i < Count; i++)
                if (this[i] != other[i]) return false;
            return true;
        }

        public override bool Equals(object? obj) => obj is BoxShadows bs && Equals(bs);
        public override int GetHashCode() => _hasFirst ? HashCode.Combine(Count, _first) : 0;
        public override string ToString()
        {
            if (Count == 0) return "none";
            if (Count == 1) return _first.ToString();
            var sb = new StringBuilder();
            for (int i = 0; i < Count; i++)
            {
                if (i > 0) sb.Append(", ");
                sb.Append(this[i].ToString());
            }
            return sb.ToString();
        }
        public static bool operator ==(BoxShadows left, BoxShadows right) => left.Equals(right);
        public static bool operator !=(BoxShadows left, BoxShadows right) => !left.Equals(right);
    }

    public abstract partial class TextTrimming
    {
        internal int FerroMode { get; }

        private sealed class FerroTextTrimming : TextTrimming
        {
            private readonly string _name;
            public FerroTextTrimming(int mode, string name) : base(mode) { _name = name; }
            public override TextCollapsingProperties CreateCollapsingProperties(TextCollapsingCreateInfo createInfo) => default!;
            public override string ToString() => _name;
        }

        protected TextTrimming() { FerroMode = 0; }
        private TextTrimming(int mode) { FerroMode = mode; }

        public static TextTrimming None { get; } = new FerroTextTrimming(0, "None");
        public static TextTrimming CharacterEllipsis { get; } = new FerroTextTrimming(1, "CharacterEllipsis");
        public static TextTrimming WordEllipsis { get; } = new FerroTextTrimming(2, "WordEllipsis");
        public static TextTrimming PrefixCharacterEllipsis { get; } = new FerroTextTrimming(1, "PrefixCharacterEllipsis");
        public static TextTrimming LeadingCharacterEllipsis { get; } = new FerroTextTrimming(1, "LeadingCharacterEllipsis");
        public static TextTrimming PathSegmentEllipsis { get; } = new FerroTextTrimming(1, "PathSegmentEllipsis");

        public static TextTrimming Parse(string s) => s?.Trim() switch
        {
            "CharacterEllipsis" => CharacterEllipsis,
            "WordEllipsis" => WordEllipsis,
            "PrefixCharacterEllipsis" => PrefixCharacterEllipsis,
            "LeadingCharacterEllipsis" => LeadingCharacterEllipsis,
            "PathSegmentEllipsis" => PathSegmentEllipsis,
            _ => None,
        };
    }

    public sealed partial class GradientStop
    {
        public GradientStop() { }
        public GradientStop(Color color, double offset)
        {
            Color = color;
            Offset = offset;
        }
    }

    public partial class GradientStops
    {
        public IReadOnlyList<ImmutableGradientStop> ToImmutable()
        {
            var arr = new ImmutableGradientStop[Count];
            for (int i = 0; i < Count; i++)
                arr[i] = new ImmutableGradientStop(this[i].Offset, this[i].Color);
            return arr;
        }
    }

    public abstract partial class GradientBrush
    {
        private GradientStops? _stops;

        protected internal GradientBrush()
        {
            _stops = new GradientStops();
            SetValue(GradientStopsProperty, _stops);
        }

        public GradientStops GradientStops
        {
            get => GetValue(GradientStopsProperty) ?? (_stops ??= new GradientStops());
            set { _stops = value; SetValue(GradientStopsProperty, value); }
        }

        IReadOnlyList<IGradientStop> IGradientBrush.GradientStops => GradientStops;
    }

    public sealed partial class LinearGradientBrush
    {
        private (ulong Handle, int Slot) _primaryOwner;
        private List<(ulong Handle, int Slot)>? _extraOwners;

        public LinearGradientBrush()
        {
            SetValue(StartPointProperty, RelativePoint.TopLeft);
            SetValue(EndPointProperty, RelativePoint.BottomRight);
        }

        internal void AttachOwner(ulong handle, int propSlot)
        {
            if (handle == 0) return;
            if (_primaryOwner.Handle == 0 || (_primaryOwner.Handle == handle && _primaryOwner.Slot == propSlot))
            {
                _primaryOwner = (handle, propSlot);
                return;
            }
            _extraOwners ??= new List<(ulong, int)>(2);
            var key = (handle, propSlot);
            if (!_extraOwners.Contains(key)) _extraOwners.Add(key);
        }

        internal void DetachOwner(ulong handle, int propSlot)
        {
            if (_primaryOwner.Handle == handle && _primaryOwner.Slot == propSlot)
            {
                _primaryOwner = default;
                if (_extraOwners != null && _extraOwners.Count > 0)
                {
                    _primaryOwner = _extraOwners[^1];
                    _extraOwners.RemoveAt(_extraOwners.Count - 1);
                }
                return;
            }
            _extraOwners?.Remove((handle, propSlot));
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (_primaryOwner.Handle == 0 || !FerroNative.IsAvailable) return;
            if (change.Property == StartPointProperty || change.Property == EndPointProperty
                || change.Property == SpreadMethodProperty || change.Property == GradientStopsProperty)
            {
                SyncToNativeHandle(_primaryOwner.Handle, _primaryOwner.Slot);
                if (_extraOwners != null)
                {
                    foreach (var (h, slot) in _extraOwners)
                        SyncToNativeHandle(h, slot);
                }
            }
        }

        internal void SyncToNativeHandle(ulong handle, int propSlot)
        {
            if (handle == 0 || !FerroNative.IsAvailable) return;
            var stops = GradientStops;
            int n = stops?.Count ?? 0;
            Span<double> offsets = n <= 16 ? stackalloc double[n] : new double[n];
            Span<uint> colors = n <= 16 ? stackalloc uint[n] : new uint[n];
            for (int i = 0; i < n; i++)
            {
                var st = stops![i];
                offsets[i] = st.Offset;
                colors[i] = st.Color.ToUInt32();
            }
            var sp = StartPoint;
            var ep = EndPoint;
            FerroNative.SetLinearGradient(
                handle, propSlot,
                sp.Point.X, sp.Point.Y, sp.Unit == RelativeUnit.Absolute,
                ep.Point.X, ep.Point.Y, ep.Unit == RelativeUnit.Absolute,
                (int)SpreadMethod,
                offsets, colors);
        }

        public override IImmutableBrush ToImmutable() =>
            new ImmutableLinearGradientBrush(this);
    }

    public abstract partial class Transform
    {
        private Visual? _primaryOwner;
        private List<Visual>? _extraOwners;

        public event EventHandler? Changed;

        internal void AttachOwner(Visual owner)
        {
            if (_primaryOwner is null || ReferenceEquals(_primaryOwner, owner))
            {
                _primaryOwner = owner;
                return;
            }
            _extraOwners ??= new List<Visual>(2);
            if (!_extraOwners.Contains(owner)) _extraOwners.Add(owner);
        }

        internal void DetachOwner(Visual owner)
        {
            if (ReferenceEquals(_primaryOwner, owner))
            {
                _primaryOwner = null;
                if (_extraOwners != null && _extraOwners.Count > 0)
                {
                    _primaryOwner = _extraOwners[^1];
                    _extraOwners.RemoveAt(_extraOwners.Count - 1);
                }
                return;
            }
            _extraOwners?.Remove(owner);
        }

        protected void RaiseChanged()
        {
            Changed?.Invoke(this, EventArgs.Empty);
            _primaryOwner?.SyncRenderTransformToNative();
            if (_extraOwners != null)
            {
                for (int i = 0; i < _extraOwners.Count; i++)
                    _extraOwners[i].SyncRenderTransformToNative();
            }
        }

        internal virtual void AccumulateInto(ref double tx, ref double ty, ref double angleDeg, ref double sx, ref double sy) { }

        public ImmutableTransform ToImmutable() => new(Value);
    }

    public sealed partial class TranslateTransform
    {
        public TranslateTransform() { }
        public TranslateTransform(double x, double y)
        {
            X = x;
            Y = y;
        }

        public override Matrix Value => Matrix.CreateTranslation(X, Y);

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == XProperty || change.Property == YProperty)
                RaiseChanged();
        }

        internal override void AccumulateInto(ref double tx, ref double ty, ref double angleDeg, ref double sx, ref double sy)
        {
            tx += X;
            ty += Y;
        }
    }

    public sealed partial class RotateTransform
    {
        public RotateTransform() { }
        public RotateTransform(double angle) { Angle = angle; }
        public RotateTransform(double angle, double centerX, double centerY)
        {
            Angle = angle;
            CenterX = centerX;
            CenterY = centerY;
        }

        public override Matrix Value
        {
            get
            {
                var rad = Angle * (Math.PI / 180.0);
                var cx = CenterX;
                var cy = CenterY;
                if (cx == 0.0 && cy == 0.0)
                    return Matrix.CreateRotation(rad);
                return Matrix.CreateTranslation(-cx, -cy) * Matrix.CreateRotation(rad) * Matrix.CreateTranslation(cx, cy);
            }
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == AngleProperty || change.Property == CenterXProperty || change.Property == CenterYProperty)
                RaiseChanged();
        }

        internal override void AccumulateInto(ref double tx, ref double ty, ref double angleDeg, ref double sx, ref double sy)
        {
            angleDeg += Angle;
        }
    }

    public sealed partial class ScaleTransform
    {
        public ScaleTransform()
        {
            SetValue(ScaleXProperty, 1.0);
            SetValue(ScaleYProperty, 1.0);
        }

        public ScaleTransform(double scaleX, double scaleY)
        {
            SetValue(ScaleXProperty, scaleX);
            SetValue(ScaleYProperty, scaleY);
        }

        public override Matrix Value => Matrix.CreateScale(ScaleX, ScaleY);

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == ScaleXProperty || change.Property == ScaleYProperty)
                RaiseChanged();
        }

        internal override void AccumulateInto(ref double tx, ref double ty, ref double angleDeg, ref double sx, ref double sy)
        {
            sx *= ScaleX;
            sy *= ScaleY;
        }
    }

    public sealed partial class MatrixTransform
    {
        public MatrixTransform()
        {
            SetValue(MatrixProperty, Matrix.Identity);
        }

        public MatrixTransform(Matrix matrix)
        {
            SetValue(MatrixProperty, matrix);
        }

        public override Matrix Value => Matrix;

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == MatrixProperty)
                RaiseChanged();
        }

        internal override void AccumulateInto(ref double tx, ref double ty, ref double angleDeg, ref double sx, ref double sy)
        {
            var m = Matrix;
            tx += m.M31;
            ty += m.M32;
            var msx = double.Hypot(m.M11, m.M12);
            var msy = double.Hypot(m.M21, m.M22);
            if (msx != 0) sx *= msx;
            if (msy != 0) sy *= msy;
            angleDeg += Math.Atan2(m.M12, m.M11) * (180.0 / Math.PI);
        }
    }

    public partial class GeometryTypeConverter
    {
        public GeometryTypeConverter() { }

        public override bool CanConvertFrom(System.ComponentModel.ITypeDescriptorContext? context, Type sourceType)
            => sourceType == typeof(string) || base.CanConvertFrom(context, sourceType);

        public override object? ConvertFrom(System.ComponentModel.ITypeDescriptorContext? context, CultureInfo? culture, object value)
        {
            if (value is string s)
                return Geometry.Parse(s);
            return base.ConvertFrom(context, culture, value);
        }
    }

    public sealed partial class TransformGroup
    {
        private Transforms? _children;
        private readonly List<Transform> _subscribed = new();

        public TransformGroup()
        {
            _children = new Transforms();
            _children.CollectionChanged += OnChildrenChanged;
            SetValue(ChildrenProperty, _children);
        }

        public Transforms Children
        {
            get => GetValue(ChildrenProperty) ?? (_children ??= CreateChildren());
            set
            {
                if (_children != null)
                    _children.CollectionChanged -= OnChildrenChanged;
                ResubscribeChildren(value);
                _children = value;
                if (_children != null)
                    _children.CollectionChanged += OnChildrenChanged;
                SetValue(ChildrenProperty, value);
                RaiseChanged();
            }
        }

        private Transforms CreateChildren()
        {
            var t = new Transforms();
            t.CollectionChanged += OnChildrenChanged;
            return t;
        }

        private void ResubscribeChildren(Transforms? list)
        {
            for (int i = 0; i < _subscribed.Count; i++)
                _subscribed[i].Changed -= OnChildTransformChanged;
            _subscribed.Clear();
            if (list != null)
            {
                foreach (var c in list)
                {
                    if (c is Transform tr)
                    {
                        tr.Changed += OnChildTransformChanged;
                        _subscribed.Add(tr);
                    }
                }
            }
        }

        private void OnChildrenChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            if (e.Action == NotifyCollectionChangedAction.Reset)
            {
                ResubscribeChildren(_children);
            }
            else
            {
                if (e.OldItems != null)
                {
                    foreach (var o in e.OldItems)
                    {
                        if (o is Transform tr)
                        {
                            tr.Changed -= OnChildTransformChanged;
                            _subscribed.Remove(tr);
                        }
                    }
                }
                if (e.NewItems != null)
                {
                    foreach (var o in e.NewItems)
                    {
                        if (o is Transform tr)
                        {
                            tr.Changed += OnChildTransformChanged;
                            _subscribed.Add(tr);
                        }
                    }
                }
            }
            RaiseChanged();
        }

        private void OnChildTransformChanged(object? sender, EventArgs e) => RaiseChanged();

        public override Matrix Value
        {
            get
            {
                var m = Matrix.Identity;
                var list = _children;
                if (list != null)
                {
                    for (int i = 0; i < list.Count; i++)
                        m *= list[i].Value;
                }
                return m;
            }
        }

        internal override void AccumulateInto(ref double tx, ref double ty, ref double angleDeg, ref double sx, ref double sy)
        {
            var list = _children;
            if (list == null) return;
            for (int i = 0; i < list.Count; i++)
                list[i].AccumulateInto(ref tx, ref ty, ref angleDeg, ref sx, ref sy);
        }
    }

    public partial class StreamGeometry
    {
        internal byte[]? Utf8PathBuffer;
        internal int Utf8PathLength;

        public StreamGeometry() { }

        public StreamGeometryContext Open() => new(this);

        public static new StreamGeometry Parse(string s)
        {
            var g = new StreamGeometry { PathData = s };
            if (!string.IsNullOrEmpty(s))
            {
                var bytes = Encoding.UTF8.GetBytes(s);
                g.Utf8PathBuffer = bytes;
                g.Utf8PathLength = bytes.Length;
            }
            return g;
        }

        public override Geometry Clone()
        {
            var g = new StreamGeometry { PathData = PathData };
            if (Utf8PathBuffer != null && Utf8PathLength > 0)
            {
                var copy = new byte[Utf8PathLength];
                Buffer.BlockCopy(Utf8PathBuffer, 0, copy, 0, Utf8PathLength);
                g.Utf8PathBuffer = copy;
                g.Utf8PathLength = Utf8PathLength;
            }
            return g;
        }

        internal ReadOnlySpan<byte> GetUtf8PathSpan()
        {
            if (Utf8PathBuffer != null && Utf8PathLength > 0)
                return Utf8PathBuffer.AsSpan(0, Utf8PathLength);
            if (!string.IsNullOrEmpty(PathData))
            {
                var bytes = Encoding.UTF8.GetBytes(PathData);
                Utf8PathBuffer = bytes;
                Utf8PathLength = bytes.Length;
                return bytes;
            }
            return ReadOnlySpan<byte>.Empty;
        }

        internal string? EnsurePathString()
        {
            if (PathData is null && Utf8PathBuffer != null && Utf8PathLength > 0)
                PathData = Encoding.UTF8.GetString(Utf8PathBuffer, 0, Utf8PathLength);
            return PathData;
        }
    }

    public partial class StreamGeometryContext
    {
        private readonly StreamGeometry? _owner;
        private readonly Avalonia.Visuals.Platform.PathGeometryContext? _pathContext;
        private byte[] _buf;
        private int _pos;

        internal StreamGeometryContext(StreamGeometry owner)
        {
            _owner = owner;
            if (owner is PathGeometry pg)
                _pathContext = new Avalonia.Visuals.Platform.PathGeometryContext(pg);
            _buf = owner.Utf8PathBuffer != null && owner.Utf8PathBuffer.Length >= 512
                ? owner.Utf8PathBuffer
                : new byte[1024];
            _pos = 0;
        }

        public StreamGeometryContext(IStreamGeometryContextImpl impl)
        {
            _buf = new byte[256];
            _pos = 0;
        }

        private void Ensure(int extra)
        {
            if (_pos + extra <= _buf.Length) return;
            int next = Math.Max(_buf.Length * 2, _pos + extra);
            Array.Resize(ref _buf, next);
        }

        private void WriteByte(byte b)
        {
            Ensure(1);
            _buf[_pos++] = b;
        }

        private void WriteDouble(double v)
        {
            if (!double.IsFinite(v)) v = 0;
            Ensure(32);
            if (Utf8Formatter.TryFormat(Math.Round(v, 2), _buf.AsSpan(_pos), out int written))
            {
                _pos += written;
            }
        }

        private void WritePoint(Point p)
        {
            WriteDouble(p.X);
            WriteByte((byte)' ');
            WriteDouble(p.Y);
        }

        public void BeginFigure(Point startPoint, bool isFilled = true)
        {
            _pathContext?.BeginFigure(startPoint, isFilled);
            if (_pos > 0) WriteByte((byte)' ');
            WriteByte((byte)'M');
            WriteByte((byte)' ');
            WritePoint(startPoint);
        }

        public void LineTo(Point point, bool isStroked = true)
        {
            _pathContext?.LineTo(point, isStroked);
            WriteByte((byte)' ');
            WriteByte((byte)'L');
            WriteByte((byte)' ');
            WritePoint(point);
        }

        public void CubicBezierTo(Point controlPoint1, Point controlPoint2, Point endPoint, bool isStroked = true)
        {
            _pathContext?.CubicBezierTo(controlPoint1, controlPoint2, endPoint, isStroked);
            WriteByte((byte)' ');
            WriteByte((byte)'C');
            WriteByte((byte)' ');
            WritePoint(controlPoint1);
            WriteByte((byte)' ');
            WritePoint(controlPoint2);
            WriteByte((byte)' ');
            WritePoint(endPoint);
        }

        public void QuadraticBezierTo(Point controlPoint, Point endPoint, bool isStroked = true)
        {
            _pathContext?.QuadraticBezierTo(controlPoint, endPoint, isStroked);
            WriteByte((byte)' ');
            WriteByte((byte)'Q');
            WriteByte((byte)' ');
            WritePoint(controlPoint);
            WriteByte((byte)' ');
            WritePoint(endPoint);
        }

        public void ArcTo(Point point, Size size, double rotationAngle, bool isLargeArc, SweepDirection sweepDirection, bool isStroked = true)
        {
            _pathContext?.ArcTo(point, size, rotationAngle, isLargeArc, sweepDirection, isStroked);
            WriteByte((byte)' ');
            WriteByte((byte)'A');
            WriteByte((byte)' ');
            WriteDouble(size.Width);
            WriteByte((byte)' ');
            WriteDouble(size.Height);
            WriteByte((byte)' ');
            WriteDouble(rotationAngle);
            WriteByte((byte)' ');
            WriteByte(isLargeArc ? (byte)'1' : (byte)'0');
            WriteByte((byte)' ');
            WriteByte(sweepDirection == SweepDirection.Clockwise ? (byte)'1' : (byte)'0');
            WriteByte((byte)' ');
            WritePoint(point);
        }

        public void PreciseArcTo(Point point, Size size, double rotationAngle, bool isLargeArc, SweepDirection sweepDirection)
            => ArcTo(point, size, rotationAngle, isLargeArc, sweepDirection, isStroked: true);

        public void EndFigure(bool isClosed)
        {
            _pathContext?.EndFigure(isClosed);
            if (isClosed)
            {
                WriteByte((byte)' ');
                WriteByte((byte)'Z');
            }
        }

        public void SetFillRule(FillRule fillRule)
        {
            _pathContext?.SetFillRule(fillRule);
        }

        public void Dispose()
        {
            _pathContext?.Dispose();
            if (_owner != null)
            {
                _owner.Utf8PathBuffer = _buf;
                _owner.Utf8PathLength = _pos;
                _owner.PathData = null;
                _owner.InvalidateGeometryInternal();
            }
        }
    }

    public sealed partial class FontManager
    {
        private static readonly FontManager s_current = new(null!);
        private readonly Dictionary<Uri, Fonts.IFontCollection> _collections = new();

        public static FontManager Current => s_current;
        public FontFamily DefaultFontFamily => FontFamily.Default;

        public void AddFontCollection(Fonts.IFontCollection fontCollection)
        {
            if (fontCollection is null) return;
            _collections[fontCollection.Key] = fontCollection;
            if (fontCollection is Fonts.FontCollectionBase fcb)
                fcb.FlushToNative();
        }

        public void RemoveFontCollection(Uri key)
        {
            if (key != null) _collections.Remove(key);
        }
    }
}

namespace Avalonia.Media.Fonts
{
    public abstract partial class FontCollectionBase
    {
        private readonly List<byte[]> _fontBuffers = new();
        private readonly List<FontFamily> _families = new();
        private bool _flushed;

        public int Count => _families.Count;
        public FontFamily this[int index] => _families[index];
        public IEnumerator<FontFamily> GetEnumerator() => _families.GetEnumerator();
        System.Collections.IEnumerator System.Collections.IEnumerable.GetEnumerator() => _families.GetEnumerator();

        protected void AddFontFamily(FontFamily fontFamily)
        {
            if (fontFamily != null && !_families.Contains(fontFamily))
                _families.Add(fontFamily);
        }

        public bool TryAddGlyphTypeface(Stream stream, out GlyphTypeface glyphTypeface)
        {
            glyphTypeface = default!;
            if (stream is null) return false;
            byte[] bytes;
            if (stream is MemoryStream ms && ms.TryGetBuffer(out var seg))
            {
                bytes = seg.ToArray();
            }
            else
            {
                using var copy = new MemoryStream();
                stream.CopyTo(copy);
                bytes = copy.ToArray();
            }
            if (bytes.Length == 0) return false;
            _fontBuffers.Add(bytes);
            if (_flushed && FerroNative.IsAvailable)
            {
                FerroNative.AddFontBytes(Key.ToString(), bytes);
            }
            return true;
        }

        internal void FlushToNative()
        {
            _flushed = true;
            if (!FerroNative.IsAvailable) return;
            var uri = Key?.ToString();
            if (string.IsNullOrEmpty(uri)) return;
            for (int i = 0; i < _fontBuffers.Count; i++)
            {
                FerroNative.AddFontBytes(uri, _fontBuffers[i]);
            }
        }
    }
}

namespace Avalonia.Media.Immutable
{
    public abstract partial class ImmutableGradientBrush
    {
        private readonly IReadOnlyList<IGradientStop> _stops;
        private readonly double _opacity;
        private readonly ITransform? _transform;
        private readonly RelativePoint _transformOrigin;
        private readonly GradientSpreadMethod _spreadMethod;
        private readonly ITransform? _relativeTransform;

        protected ImmutableGradientBrush(GradientBrush? source)
            : this(source?.GradientStops?.ToImmutable() ?? Array.Empty<ImmutableGradientStop>(),
                   source?.Opacity ?? 1.0, source?.Transform is Transform t ? t.ToImmutable() : null,
                   source?.TransformOrigin, source?.SpreadMethod ?? GradientSpreadMethod.Pad,
                   source?.RelativeTransform is Transform rt ? rt.ToImmutable() : null)
        { }

        protected ImmutableGradientBrush(
            IReadOnlyList<ImmutableGradientStop> gradientStops,
            double opacity,
            ImmutableTransform? transform,
            RelativePoint? transformOrigin,
            GradientSpreadMethod spreadMethod)
            : this(gradientStops, opacity, transform, transformOrigin, spreadMethod, null)
        { }

        protected ImmutableGradientBrush(
            IReadOnlyList<ImmutableGradientStop> gradientStops,
            double opacity,
            ImmutableTransform? transform,
            RelativePoint? transformOrigin,
            GradientSpreadMethod spreadMethod,
            ImmutableTransform? relativeTransform)
        {
            _stops = gradientStops ?? Array.Empty<ImmutableGradientStop>();
            _opacity = opacity;
            _transform = transform;
            _transformOrigin = transformOrigin ?? RelativePoint.TopLeft;
            _spreadMethod = spreadMethod;
            _relativeTransform = relativeTransform;
        }

        protected internal ImmutableGradientBrush()
        {
            _stops = Array.Empty<IGradientStop>();
            _opacity = 1.0;
            _transformOrigin = RelativePoint.TopLeft;
        }

        public IReadOnlyList<IGradientStop> GradientStops => _stops;
        public double Opacity => _opacity;
        public ITransform? Transform => _transform;
        public RelativePoint TransformOrigin => _transformOrigin;
        public GradientSpreadMethod SpreadMethod => _spreadMethod;
        public ITransform? RelativeTransform => _relativeTransform;
    }

    public partial class ImmutableGradientStop
    {
        private readonly double _offset;
        private readonly Color _color;

        public ImmutableGradientStop(double offset, Color color)
        {
            _offset = offset;
            _color = color;
        }

        public double Offset => _offset;
        public Color Color => _color;
    }

    public partial class ImmutableLinearGradientBrush
    {
        private readonly RelativePoint _startPoint;
        private readonly RelativePoint _endPoint;

        public ImmutableLinearGradientBrush(LinearGradientBrush? source)
            : base(source)
        {
            _startPoint = source?.StartPoint ?? RelativePoint.TopLeft;
            _endPoint = source?.EndPoint ?? RelativePoint.BottomRight;
        }

        public ImmutableLinearGradientBrush(
            IReadOnlyList<ImmutableGradientStop> gradientStops,
            double opacity = 1d,
            ImmutableTransform? transform = null,
            RelativePoint? transformOrigin = default,
            GradientSpreadMethod spreadMethod = GradientSpreadMethod.Pad,
            RelativePoint? startPoint = default,
            RelativePoint? endPoint = default)
            : base(gradientStops, opacity, transform, transformOrigin, spreadMethod)
        {
            _startPoint = startPoint ?? RelativePoint.TopLeft;
            _endPoint = endPoint ?? RelativePoint.BottomRight;
        }

        public ImmutableLinearGradientBrush(
            IReadOnlyList<ImmutableGradientStop> gradientStops,
            double opacity,
            ImmutableTransform? transform,
            RelativePoint? transformOrigin,
            GradientSpreadMethod spreadMethod,
            RelativePoint? startPoint,
            RelativePoint? endPoint,
            ImmutableTransform? relativeTransform)
            : base(gradientStops, opacity, transform, transformOrigin, spreadMethod, relativeTransform)
        {
            _startPoint = startPoint ?? RelativePoint.TopLeft;
            _endPoint = endPoint ?? RelativePoint.BottomRight;
        }

        public RelativePoint StartPoint => _startPoint;
        public RelativePoint EndPoint => _endPoint;
    }

    public partial class ImmutablePen
    {
        private readonly IBrush? _brush;
        private readonly double _thickness;
        private readonly IDashStyle? _dashStyle;
        private readonly PenLineCap _lineCap;
        private readonly PenLineJoin _lineJoin;
        private readonly double _miterLimit;

        public ImmutablePen(
            uint color,
            double thickness = 1d,
            ImmutableDashStyle? dashStyle = null,
            PenLineCap lineCap = PenLineCap.Flat,
            PenLineJoin lineJoin = PenLineJoin.Miter,
            double miterLimit = 10d)
            : this(new ImmutableSolidColorBrush(color), thickness, dashStyle, lineCap, lineJoin, miterLimit)
        { }

        public ImmutablePen(
            IImmutableBrush? brush,
            double thickness = 1d,
            ImmutableDashStyle? dashStyle = null,
            PenLineCap lineCap = PenLineCap.Flat,
            PenLineJoin lineJoin = PenLineJoin.Miter,
            double miterLimit = 10d)
        {
            _brush = brush;
            _thickness = thickness;
            _dashStyle = dashStyle;
            _lineCap = lineCap;
            _lineJoin = lineJoin;
            _miterLimit = miterLimit;
        }

        public IBrush? Brush => _brush;
        public double Thickness => _thickness;
        public IDashStyle? DashStyle => _dashStyle;
        public PenLineCap LineCap => _lineCap;
        public PenLineJoin LineJoin => _lineJoin;
        public double MiterLimit => _miterLimit;

        public bool Equals(IPen? other) =>
            other != null && Equals(_brush, other.Brush) && _thickness.Equals(other.Thickness)
            && _lineCap == other.LineCap && _lineJoin == other.LineJoin && _miterLimit.Equals(other.MiterLimit);

        public override bool Equals(object? obj) => obj is IPen p && Equals(p);
        public override int GetHashCode() => HashCode.Combine(_brush, _thickness, _lineCap, _lineJoin, _miterLimit);
    }

    public partial class ImmutableTransform
    {
        private readonly Matrix _matrix;
        public ImmutableTransform(Matrix matrix) { _matrix = matrix; }
        public Matrix Value => _matrix;
    }
}
