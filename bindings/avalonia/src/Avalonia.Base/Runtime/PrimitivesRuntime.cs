#nullable enable
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Runtime.CompilerServices;
using Avalonia.Media;
using Avalonia.Media.Immutable;

namespace Avalonia.Data
{
    public readonly partial struct Optional<T>
    {
        private readonly T _value;
        private readonly bool _hasValue;

        public Optional(T value)
        {
            _value = value;
            _hasValue = true;
        }

        public static Optional<T> Empty => default;
        public bool HasValue => _hasValue;
        public T Value => _hasValue ? _value : throw new InvalidOperationException("Optional has no value.");

        public T GetValueOrDefault() => _hasValue ? _value : default!;
        public T GetValueOrDefault(T defaultValue) => _hasValue ? _value : defaultValue;
        public TResult GetValueOrDefault<TResult>() => _hasValue && _value is TResult r ? r : default!;
        public TResult GetValueOrDefault<TResult>(TResult defaultValue) => _hasValue && _value is TResult r ? r : defaultValue;
        public Optional<object?> ToObject() => _hasValue ? new Optional<object?>(_value) : default;
        public bool Equals(Optional<T> other) => _hasValue == other._hasValue && (!_hasValue || EqualityComparer<T>.Default.Equals(_value, other._value));
        public override bool Equals(object? obj) => obj is Optional<T> o && Equals(o);
        public override int GetHashCode() => _hasValue ? HashCode.Combine(true, _value) : 0;
        public override string ToString() => _hasValue ? (_value?.ToString() ?? "(null)") : "(empty)";

        public static implicit operator Optional<T>(T value) => new(value);
        public static bool operator ==(Optional<T> x, Optional<T> y) => x.Equals(y);
        public static bool operator !=(Optional<T> x, Optional<T> y) => !x.Equals(y);
    }

    public readonly partial struct BindingValue<T>
    {
        private readonly T _value;
        private readonly BindingValueType _type;
        private readonly Exception? _error;

        public BindingValue(T value)
        {
            _value = value;
            _type = BindingValueType.Value;
            _error = null;
        }

        private BindingValue(BindingValueType type, T value, Exception? error)
        {
            _type = type;
            _value = value;
            _error = error;
        }

        public static BindingValue<T> Unset => new(BindingValueType.UnsetValue, default!, null);
        public static BindingValue<T> DoNothing => new(BindingValueType.DoNothing, default!, null);

        public BindingValueType Type => _type;
        public bool HasValue => _type.HasFlag(BindingValueType.HasValue);
        public bool HasError => _type.HasFlag(BindingValueType.HasError);
        public T Value => HasValue ? _value : throw new InvalidOperationException("BindingValue has no value.");
        public Exception? Error => _error;

        public static BindingValue<T> BindingError(Exception e) => new(BindingValueType.BindingError, default!, e);
        public static BindingValue<T> BindingError(Exception e, T fallbackValue) => new(BindingValueType.BindingErrorWithFallback, fallbackValue, e);
        public static BindingValue<T> BindingError(Exception e, Optional<T> fallbackValue) => fallbackValue.HasValue ? BindingError(e, fallbackValue.Value) : BindingError(e);
        public static BindingValue<T> DataValidationError(Exception e) => new(BindingValueType.DataValidationError, default!, e);
        public static BindingValue<T> DataValidationError(Exception e, T fallbackValue) => new(BindingValueType.DataValidationErrorWithFallback, fallbackValue, e);
        public static BindingValue<T> DataValidationError(Exception e, Optional<T> fallbackValue) => fallbackValue.HasValue ? DataValidationError(e, fallbackValue.Value) : DataValidationError(e);

        public static BindingValue<T> FromUntyped(object? value) => FromUntyped(value, typeof(T));
        public static BindingValue<T> FromUntyped(object? value, Type targetType)
        {
            if (ReferenceEquals(value, AvaloniaProperty.UnsetValue)) return Unset;
            if (ReferenceEquals(value, BindingOperations.DoNothing)) return DoNothing;
            if (value is T tv) return new BindingValue<T>(tv);
            if (value is null && (!typeof(T).IsValueType || Nullable.GetUnderlyingType(typeof(T)) != null))
                return new BindingValue<T>(default!);
            try
            {
                var conv = FerroTypeConverter.Convert(value, typeof(T));
                if (conv is T tc) return new BindingValue<T>(tc);
            }
            catch (Exception ex)
            {
                return BindingError(ex);
            }
            return Unset;
        }

        public T GetValueOrDefault() => HasValue ? _value : default!;
        public T GetValueOrDefault(T defaultValue) => HasValue ? _value : defaultValue;
        public TResult GetValueOrDefault<TResult>() => HasValue && _value is TResult r ? r : default!;
        public TResult GetValueOrDefault<TResult>(TResult defaultValue) => HasValue && _value is TResult r ? r : defaultValue;
        public Optional<T> ToOptional() => HasValue ? new Optional<T>(_value) : default;
        public object? ToUntyped() => _type == BindingValueType.UnsetValue ? AvaloniaProperty.UnsetValue : _type == BindingValueType.DoNothing ? BindingOperations.DoNothing : _value;
        public BindingValue<T> WithValue(T value) => new(_type | BindingValueType.HasValue, value, _error);
        public bool Equals(BindingValue<T> other) => _type == other._type && EqualityComparer<T>.Default.Equals(_value, other._value) && Equals(_error, other._error);
        public override bool Equals(object? obj) => obj is BindingValue<T> o && Equals(o);
        public override int GetHashCode() => HashCode.Combine(_type, _value, _error);
        public override string ToString() => HasValue ? (_value?.ToString() ?? "(null)") : _type.ToString();

        public static implicit operator BindingValue<T>(T value) => new(value);
        public static bool operator ==(BindingValue<T> left, BindingValue<T> right) => left.Equals(right);
        public static bool operator !=(BindingValue<T> left, BindingValue<T> right) => !left.Equals(right);
    }
}

namespace Avalonia
{
    public sealed partial class UnsetValueType
    {
        internal static readonly UnsetValueType Instance = new();
        public override string ToString() => "(unset)";
    }

    public readonly partial struct Point
    {
        private readonly double _x;
        private readonly double _y;

        public Point(double x, double y) { _x = x; _y = y; }
        public double X => _x;
        public double Y => _y;

        public void Deconstruct(out double x, out double y) { x = _x; y = _y; }
        public Point WithX(double x) => new(x, _y);
        public Point WithY(double y) => new(_x, y);
        public Point Transform(Matrix transform) => new(
            _x * transform.M11 + _y * transform.M21 + transform.M31,
            _x * transform.M12 + _y * transform.M22 + transform.M32);
        public static double Distance(Point value1, Point value2) => double.Hypot(value2._x - value1._x, value2._y - value1._y);
        public static Point Parse(string s)
        {
            var parts = s.Split(new[] { ',', ' ' }, StringSplitOptions.RemoveEmptyEntries);
            if (parts.Length != 2) throw new FormatException($"Invalid Point: '{s}'");
            return new(double.Parse(parts[0], CultureInfo.InvariantCulture), double.Parse(parts[1], CultureInfo.InvariantCulture));
        }
        public bool Equals(Point other) => _x.Equals(other._x) && _y.Equals(other._y);
        public bool NearlyEquals(Point other) => Math.Abs(_x - other._x) < 1e-6 && Math.Abs(_y - other._y) < 1e-6;
        public override bool Equals(object? obj) => obj is Point p && Equals(p);
        public override int GetHashCode() => HashCode.Combine(_x, _y);
        public override string ToString() => string.Format(CultureInfo.InvariantCulture, "{0}, {1}", _x, _y);

        public static implicit operator Vector(Point p) => new(p._x, p._y);
        public static Point operator -(Point a) => new(-a._x, -a._y);
        public static bool operator ==(Point left, Point right) => left.Equals(right);
        public static bool operator !=(Point left, Point right) => !left.Equals(right);
        public static Point operator +(Point a, Point b) => new(a._x + b._x, a._y + b._y);
        public static Point operator +(Point a, Vector b) => new(a._x + b.X, a._y + b.Y);
        public static Point operator -(Point a, Point b) => new(a._x - b._x, a._y - b._y);
        public static Point operator -(Point a, Vector b) => new(a._x - b.X, a._y - b.Y);
        public static Point operator *(Point p, double k) => new(p._x * k, p._y * k);
        public static Point operator *(double k, Point p) => new(p._x * k, p._y * k);
        public static Point operator /(Point p, double k) => new(p._x / k, p._y / k);
        public static Point operator *(Point p, Matrix m) => p.Transform(m);
    }

    public readonly partial struct Vector
    {
        private readonly double _x;
        private readonly double _y;

        public Vector(double x, double y) { _x = x; _y = y; }
        public double X => _x;
        public double Y => _y;
        public double Length => double.Hypot(_x, _y);
        public double SquaredLength => _x * _x + _y * _y;
        public static Vector Zero => new(0, 0);
        public static Vector One => new(1, 1);
        public static Vector UnitX => new(1, 0);
        public static Vector UnitY => new(0, 1);

        public void Deconstruct(out double x, out double y) { x = _x; y = _y; }
        public Vector WithX(double x) => new(x, _y);
        public Vector WithY(double y) => new(_x, y);
        public Vector Abs() => new(Math.Abs(_x), Math.Abs(_y));
        public Vector Normalize() { var len = Length; return len > 0 ? new(_x / len, _y / len) : Zero; }
        public Vector Negate() => new(-_x, -_y);
        public static Vector Add(Vector a, Vector b) => new(a._x + b._x, a._y + b._y);
        public static Vector Subtract(Vector a, Vector b) => new(a._x - b._x, a._y - b._y);
        public static Vector Multiply(Vector a, Vector b) => new(a._x * b._x, a._y * b._y);
        public static Vector Multiply(Vector vector, double scalar) => new(vector._x * scalar, vector._y * scalar);
        public static Vector Divide(Vector a, Vector b) => new(a._x / b._x, a._y / b._y);
        public static Vector Divide(Vector vector, double scalar) => new(vector._x / scalar, vector._y / scalar);
        public static Vector Negate(Vector vector) => new(-vector._x, -vector._y);
        public static Vector Normalize(Vector vector) => vector.Normalize();
        public static double Distance(Vector value1, Vector value2) => Math.Sqrt(DistanceSquared(value1, value2));
        public static double DistanceSquared(Vector value1, Vector value2) { var dx = value1._x - value2._x; var dy = value1._y - value2._y; return dx * dx + dy * dy; }
        public static double Dot(Vector a, Vector b) => a._x * b._x + a._y * b._y;
        public static double Cross(Vector a, Vector b) => a._x * b._y - a._y * b._x;
        public static Vector Clamp(Vector value, Vector min, Vector max) => new(Math.Clamp(value._x, min._x, max._x), Math.Clamp(value._y, min._y, max._y));
        public static Vector Max(Vector left, Vector right) => new(Math.Max(left._x, right._x), Math.Max(left._y, right._y));
        public static Vector Min(Vector left, Vector right) => new(Math.Min(left._x, right._x), Math.Min(left._y, right._y));
        public static Vector Parse(string s)
        {
            var p = Point.Parse(s);
            return new(p.X, p.Y);
        }
        public bool Equals(Vector other) => _x.Equals(other._x) && _y.Equals(other._y);
        public bool NearlyEquals(Vector other) => Math.Abs(_x - other._x) < 1e-6 && Math.Abs(_y - other._y) < 1e-6;
        public override bool Equals(object? obj) => obj is Vector v && Equals(v);
        public override int GetHashCode() => HashCode.Combine(_x, _y);
        public override string ToString() => string.Format(CultureInfo.InvariantCulture, "{0}, {1}", _x, _y);

        public static implicit operator Vector(System.Numerics.Vector2 v) => new(v.X, v.Y);
        public static explicit operator Point(Vector a) => new(a._x, a._y);
        public static Vector operator -(Vector a) => new(-a._x, -a._y);
        public static Vector operator +(Vector a, Vector b) => new(a._x + b._x, a._y + b._y);
        public static Vector operator -(Vector a, Vector b) => new(a._x - b._x, a._y - b._y);
        public static double operator *(Vector a, Vector b) => Dot(a, b);
        public static Vector operator *(Vector v, double scale) => new(v._x * scale, v._y * scale);
        public static Vector operator *(double scale, Vector v) => new(v._x * scale, v._y * scale);
        public static Vector operator /(Vector v, double scale) => new(v._x / scale, v._y / scale);
        public static bool operator ==(Vector left, Vector right) => left.Equals(right);
        public static bool operator !=(Vector left, Vector right) => !left.Equals(right);
    }

    public readonly partial struct Size
    {
        private readonly double _width;
        private readonly double _height;

        public static readonly Size Infinity = new(double.PositiveInfinity, double.PositiveInfinity);

        public Size(double width, double height) { _width = width; _height = height; }
        public double Width => _width;
        public double Height => _height;
        public double AspectRatio => _height == 0 ? 0 : _width / _height;

        public void Deconstruct(out double width, out double height) { width = _width; height = _height; }
        public Size WithWidth(double width) => new(width, _height);
        public Size WithHeight(double height) => new(_width, height);
        public Size Constrain(Size constraint) => new(Math.Min(_width, constraint._width), Math.Min(_height, constraint._height));
        public Size Deflate(Thickness thickness) => new(Math.Max(0, _width - thickness.Left - thickness.Right), Math.Max(0, _height - thickness.Top - thickness.Bottom));
        public Size Inflate(Thickness thickness) => new(_width + thickness.Left + thickness.Right, _height + thickness.Top + thickness.Bottom);
        public static Size Parse(string s)
        {
            var p = Point.Parse(s);
            return new(p.X, p.Y);
        }
        public bool Equals(Size other) => _width.Equals(other._width) && _height.Equals(other._height);
        public bool NearlyEquals(Size other) => Math.Abs(_width - other._width) < 1e-6 && Math.Abs(_height - other._height) < 1e-6;
        public override bool Equals(object? obj) => obj is Size sz && Equals(sz);
        public override int GetHashCode() => HashCode.Combine(_width, _height);
        public override string ToString() => string.Format(CultureInfo.InvariantCulture, "{0}, {1}", _width, _height);

        public static bool operator ==(Size left, Size right) => left.Equals(right);
        public static bool operator !=(Size left, Size right) => !left.Equals(right);
        public static Size operator +(Size size, Size toAdd) => new(size._width + toAdd._width, size._height + toAdd._height);
        public static Size operator -(Size size, Size toSubtract) => new(size._width - toSubtract._width, size._height - toSubtract._height);
        public static Size operator *(Size size, Vector scale) => new(size._width * scale.X, size._height * scale.Y);
        public static Size operator *(Size size, double scale) => new(size._width * scale, size._height * scale);
        public static Size operator /(Size size, Vector scale) => new(size._width / scale.X, size._height / scale.Y);
        public static Size operator /(Size size, double scale) => new(size._width / scale, size._height / scale);
        public static Vector operator /(Size left, Size right) => new(left._width / right._width, left._height / right._height);
    }

    public readonly partial struct Rect
    {
        private readonly double _x, _y, _width, _height;

        public Rect(double x, double y, double width, double height) { _x = x; _y = y; _width = width; _height = height; }
        public Rect(Size size) : this(0, 0, size.Width, size.Height) { }
        public Rect(Point position, Size size) : this(position.X, position.Y, size.Width, size.Height) { }
        public Rect(Point topLeft, Point bottomRight) : this(topLeft.X, topLeft.Y, bottomRight.X - topLeft.X, bottomRight.Y - topLeft.Y) { }

        public double X => _x;
        public double Y => _y;
        public double Width => _width;
        public double Height => _height;
        public double Left => _x;
        public double Top => _y;
        public double Right => _x + _width;
        public double Bottom => _y + _height;
        public Point Position => new(_x, _y);
        public Size Size => new(_width, _height);
        public Point TopLeft => new(_x, _y);
        public Point TopRight => new(_x + _width, _y);
        public Point BottomLeft => new(_x, _y + _height);
        public Point BottomRight => new(_x + _width, _y + _height);
        public Point Center => new(_x + _width * 0.5, _y + _height * 0.5);

        public Rect WithX(double x) => new(x, _y, _width, _height);
        public Rect WithY(double y) => new(_x, y, _width, _height);
        public Rect WithWidth(double width) => new(_x, _y, width, _height);
        public Rect WithHeight(double height) => new(_x, _y, _width, height);
        public bool Contains(Point p) => p.X >= _x && p.X <= Right && p.Y >= _y && p.Y <= Bottom;
        public bool ContainsExclusive(Point p) => p.X >= _x && p.X < Right && p.Y >= _y && p.Y < Bottom;
        public bool Contains(Rect r) => Contains(r.TopLeft) && Contains(r.BottomRight);
        public Rect Translate(Vector offset) => new(_x + offset.X, _y + offset.Y, _width, _height);
        public Rect Inflate(double thickness) => Inflate(new Thickness(thickness));
        public Rect Inflate(Thickness thickness) => new(_x - thickness.Left, _y - thickness.Top, _width + thickness.Left + thickness.Right, _height + thickness.Top + thickness.Bottom);
        public Rect Deflate(double thickness) => Deflate(new Thickness(thickness));
        public Rect Deflate(Thickness thickness) => new(_x + thickness.Left, _y + thickness.Top, Math.Max(0, _width - thickness.Left - thickness.Right), Math.Max(0, _height - thickness.Top - thickness.Bottom));
        public bool Intersects(Rect rect) => rect.Left < Right && Left < rect.Right && rect.Top < Bottom && Top < rect.Bottom;
        public Rect Intersect(Rect rect)
        {
            double l = Math.Max(Left, rect.Left), t = Math.Max(Top, rect.Top);
            double r = Math.Min(Right, rect.Right), b = Math.Min(Bottom, rect.Bottom);
            return r > l && b > t ? new(l, t, r - l, b - t) : default;
        }
        public Rect Union(Rect rect)
        {
            if (_width == 0 && _height == 0) return rect;
            if (rect._width == 0 && rect._height == 0) return this;
            double l = Math.Min(Left, rect.Left), t = Math.Min(Top, rect.Top);
            double r = Math.Max(Right, rect.Right), b = Math.Max(Bottom, rect.Bottom);
            return new(l, t, r - l, b - t);
        }
        public Rect CenterRect(Rect rect) => new(_x + (_width - rect._width) * 0.5, _y + (_height - rect._height) * 0.5, rect._width, rect._height);
        public Rect Normalize()
        {
            if (!double.IsFinite(_x) || !double.IsFinite(_y) || !double.IsFinite(_width) || !double.IsFinite(_height))
                return default;
            double x = _x, y = _y, w = _width, h = _height;
            if (w < 0) { x += w; w = -w; }
            if (h < 0) { y += h; h = -h; }
            return new(x, y, w, h);
        }
        public Rect TransformToAABB(Matrix matrix)
        {
            var p1 = TopLeft.Transform(matrix);
            var p2 = TopRight.Transform(matrix);
            var p3 = BottomLeft.Transform(matrix);
            var p4 = BottomRight.Transform(matrix);
            double minX = Math.Min(Math.Min(p1.X, p2.X), Math.Min(p3.X, p4.X));
            double maxX = Math.Max(Math.Max(p1.X, p2.X), Math.Max(p3.X, p4.X));
            double minY = Math.Min(Math.Min(p1.Y, p2.Y), Math.Min(p3.Y, p4.Y));
            double maxY = Math.Max(Math.Max(p1.Y, p2.Y), Math.Max(p3.Y, p4.Y));
            return new(minX, minY, maxX - minX, maxY - minY);
        }
        public static Rect Parse(string s)
        {
            var parts = s.Split(new[] { ',', ' ' }, StringSplitOptions.RemoveEmptyEntries);
            if (parts.Length != 4) throw new FormatException($"Invalid Rect: '{s}'");
            return new(
                double.Parse(parts[0], CultureInfo.InvariantCulture),
                double.Parse(parts[1], CultureInfo.InvariantCulture),
                double.Parse(parts[2], CultureInfo.InvariantCulture),
                double.Parse(parts[3], CultureInfo.InvariantCulture));
        }
        public bool Equals(Rect other) => _x.Equals(other._x) && _y.Equals(other._y) && _width.Equals(other._width) && _height.Equals(other._height);
        public override bool Equals(object? obj) => obj is Rect r && Equals(r);
        public override int GetHashCode() => HashCode.Combine(_x, _y, _width, _height);
        public override string ToString() => string.Format(CultureInfo.InvariantCulture, "{0}, {1}, {2}, {3}", _x, _y, _width, _height);

        public static bool operator ==(Rect left, Rect right) => left.Equals(right);
        public static bool operator !=(Rect left, Rect right) => !left.Equals(right);
        public static Rect operator *(Rect rect, Vector scale) => new(rect._x * scale.X, rect._y * scale.Y, rect._width * scale.X, rect._height * scale.Y);
        public static Rect operator *(Rect rect, double scale) => new(rect._x * scale, rect._y * scale, rect._width * scale, rect._height * scale);
        public static Rect operator /(Rect rect, Vector scale) => new(rect._x / scale.X, rect._y / scale.Y, rect._width / scale.X, rect._height / scale.Y);
    }

    public readonly partial struct Thickness
    {
        private readonly double _left, _top, _right, _bottom;

        public Thickness(double uniformLength) { _left = _top = _right = _bottom = uniformLength; }
        public Thickness(double horizontal, double vertical) { _left = _right = horizontal; _top = _bottom = vertical; }
        public Thickness(double left, double top, double right, double bottom) { _left = left; _top = top; _right = right; _bottom = bottom; }

        public double Left => _left;
        public double Top => _top;
        public double Right => _right;
        public double Bottom => _bottom;
        public bool IsUniform => _left.Equals(_top) && _left.Equals(_right) && _left.Equals(_bottom);

        public void Deconstruct(out double left, out double top, out double right, out double bottom) { left = _left; top = _top; right = _right; bottom = _bottom; }
        public static Thickness Parse(string s)
        {
            var parts = s.Split(new[] { ',', ' ' }, StringSplitOptions.RemoveEmptyEntries);
            return parts.Length switch
            {
                1 => new(double.Parse(parts[0], CultureInfo.InvariantCulture)),
                2 => new(double.Parse(parts[0], CultureInfo.InvariantCulture), double.Parse(parts[1], CultureInfo.InvariantCulture)),
                4 => new(
                    double.Parse(parts[0], CultureInfo.InvariantCulture),
                    double.Parse(parts[1], CultureInfo.InvariantCulture),
                    double.Parse(parts[2], CultureInfo.InvariantCulture),
                    double.Parse(parts[3], CultureInfo.InvariantCulture)),
                _ => throw new FormatException($"Invalid Thickness: '{s}'"),
            };
        }
        public bool Equals(Thickness other) => _left.Equals(other._left) && _top.Equals(other._top) && _right.Equals(other._right) && _bottom.Equals(other._bottom);
        public override bool Equals(object? obj) => obj is Thickness t && Equals(t);
        public override int GetHashCode() => HashCode.Combine(_left, _top, _right, _bottom);
        public override string ToString() => IsUniform
            ? _left.ToString(CultureInfo.InvariantCulture)
            : string.Format(CultureInfo.InvariantCulture, "{0},{1},{2},{3}", _left, _top, _right, _bottom);

        public static bool operator ==(Thickness a, Thickness b) => a.Equals(b);
        public static bool operator !=(Thickness a, Thickness b) => !a.Equals(b);
        public static Thickness operator +(Thickness a, Thickness b) => new(a._left + b._left, a._top + b._top, a._right + b._right, a._bottom + b._bottom);
        public static Thickness operator -(Thickness a, Thickness b) => new(a._left - b._left, a._top - b._top, a._right - b._right, a._bottom - b._bottom);
        public static Thickness operator *(Thickness a, double b) => new(a._left * b, a._top * b, a._right * b, a._bottom * b);
        public static Size operator +(Size size, Thickness thickness) => size.Inflate(thickness);
        public static Size operator -(Size size, Thickness thickness) => size.Deflate(thickness);
    }

    public readonly partial struct CornerRadius
    {
        private readonly double _tl, _tr, _br, _bl;

        public CornerRadius(double uniformRadius) { _tl = _tr = _br = _bl = uniformRadius; }
        public CornerRadius(double top, double bottom) { _tl = _tr = top; _br = _bl = bottom; }
        public CornerRadius(double topLeft, double topRight, double bottomRight, double bottomLeft) { _tl = topLeft; _tr = topRight; _br = bottomRight; _bl = bottomLeft; }

        public double TopLeft => _tl;
        public double TopRight => _tr;
        public double BottomRight => _br;
        public double BottomLeft => _bl;
        public bool IsUniform => _tl.Equals(_tr) && _tl.Equals(_br) && _tl.Equals(_bl);

        public static CornerRadius Parse(string s)
        {
            var parts = s.Split(new[] { ',', ' ' }, StringSplitOptions.RemoveEmptyEntries);
            return parts.Length switch
            {
                1 => new(double.Parse(parts[0], CultureInfo.InvariantCulture)),
                2 => new(double.Parse(parts[0], CultureInfo.InvariantCulture), double.Parse(parts[1], CultureInfo.InvariantCulture)),
                4 => new(
                    double.Parse(parts[0], CultureInfo.InvariantCulture),
                    double.Parse(parts[1], CultureInfo.InvariantCulture),
                    double.Parse(parts[2], CultureInfo.InvariantCulture),
                    double.Parse(parts[3], CultureInfo.InvariantCulture)),
                _ => throw new FormatException($"Invalid CornerRadius: '{s}'"),
            };
        }
        public bool Equals(CornerRadius other) => _tl.Equals(other._tl) && _tr.Equals(other._tr) && _br.Equals(other._br) && _bl.Equals(other._bl);
        public override bool Equals(object? obj) => obj is CornerRadius cr && Equals(cr);
        public override int GetHashCode() => HashCode.Combine(_tl, _tr, _br, _bl);
        public override string ToString() => IsUniform
            ? _tl.ToString(CultureInfo.InvariantCulture)
            : string.Format(CultureInfo.InvariantCulture, "{0},{1},{2},{3}", _tl, _tr, _br, _bl);
        public static bool operator ==(CornerRadius left, CornerRadius right) => left.Equals(right);
        public static bool operator !=(CornerRadius left, CornerRadius right) => !left.Equals(right);
    }

    public readonly partial struct PixelPoint
    {
        public static readonly PixelPoint Origin = new(0, 0);
        private readonly int _x, _y;
        public PixelPoint(int x, int y) { _x = x; _y = y; }
        public int X => _x;
        public int Y => _y;
        public PixelPoint WithX(int x) => new(x, _y);
        public PixelPoint WithY(int y) => new(_x, y);
        public Point ToPoint(double scale) => new(_x / scale, _y / scale);
        public Point ToPoint(Vector scale) => new(_x / scale.X, _y / scale.Y);
        public Point ToPointWithDpi(double dpi) => ToPoint(dpi / 96.0);
        public Point ToPointWithDpi(Vector dpi) => ToPoint(new Vector(dpi.X / 96.0, dpi.Y / 96.0));
        public static PixelPoint FromPoint(Point point, double scale) => new((int)(point.X * scale), (int)(point.Y * scale));
        public static PixelPoint FromPoint(Point point, Vector scale) => new((int)(point.X * scale.X), (int)(point.Y * scale.Y));
        public static PixelPoint FromPointWithDpi(Point point, double dpi) => FromPoint(point, dpi / 96.0);
        public static PixelPoint FromPointWithDpi(Point point, Vector dpi) => FromPoint(point, new Vector(dpi.X / 96.0, dpi.Y / 96.0));
        public static PixelPoint Parse(string s)
        {
            var parts = s.Split(new[] { ',', ' ' }, StringSplitOptions.RemoveEmptyEntries);
            if (parts.Length != 2) throw new FormatException($"Invalid PixelPoint: '{s}'");
            return new(int.Parse(parts[0], CultureInfo.InvariantCulture), int.Parse(parts[1], CultureInfo.InvariantCulture));
        }
        public bool Equals(PixelPoint other) => _x == other._x && _y == other._y;
        public override bool Equals(object? obj) => obj is PixelPoint p && Equals(p);
        public override int GetHashCode() => HashCode.Combine(_x, _y);
        public override string ToString() => $"{_x}, {_y}";
        public static bool operator ==(PixelPoint left, PixelPoint right) => left.Equals(right);
        public static bool operator !=(PixelPoint left, PixelPoint right) => !left.Equals(right);
        public static PixelPoint operator +(PixelPoint a, PixelPoint b) => new(a._x + b._x, a._y + b._y);
        public static PixelPoint operator +(PixelPoint a, PixelVector b) => new(a._x + b.X, a._y + b.Y);
        public static PixelPoint operator -(PixelPoint a, PixelPoint b) => new(a._x - b._x, a._y - b._y);
        public static PixelPoint operator -(PixelPoint a, PixelVector b) => new(a._x - b.X, a._y - b.Y);
        public static implicit operator PixelVector(PixelPoint p) => new(p._x, p._y);
    }

    public readonly partial struct PixelSize
    {
        private readonly int _width, _height;
        public PixelSize(int width, int height) { _width = width; _height = height; }
        public int Width => _width;
        public int Height => _height;
        public double AspectRatio => _height == 0 ? 0 : (double)_width / _height;
        public PixelSize WithWidth(int width) => new(width, _height);
        public PixelSize WithHeight(int height) => new(_width, height);
        public Size ToSize(double scale) => new(_width / scale, _height / scale);
        public Size ToSize(Vector scale) => new(_width / scale.X, _height / scale.Y);
        public Size ToSizeWithDpi(double dpi) => ToSize(dpi / 96.0);
        public Size ToSizeWithDpi(Vector dpi) => ToSize(new Vector(dpi.X / 96.0, dpi.Y / 96.0));
        public static PixelSize FromSize(Size size, double scale) => new((int)Math.Ceiling(size.Width * scale), (int)Math.Ceiling(size.Height * scale));
        public bool Equals(PixelSize other) => _width == other._width && _height == other._height;
        public override bool Equals(object? obj) => obj is PixelSize s && Equals(s);
        public override int GetHashCode() => HashCode.Combine(_width, _height);
        public override string ToString() => $"{_width}, {_height}";
        public static bool operator ==(PixelSize left, PixelSize right) => left.Equals(right);
        public static bool operator !=(PixelSize left, PixelSize right) => !left.Equals(right);
    }

    public readonly partial struct PixelRect
    {
        private readonly int _x, _y, _width, _height;
        public PixelRect(int x, int y, int width, int height) { _x = x; _y = y; _width = width; _height = height; }
        public PixelRect(PixelSize size) : this(0, 0, size.Width, size.Height) { }
        public PixelRect(PixelPoint position, PixelSize size) : this(position.X, position.Y, size.Width, size.Height) { }
        public PixelRect(PixelPoint topLeft, PixelPoint bottomRight) : this(topLeft.X, topLeft.Y, bottomRight.X - topLeft.X, bottomRight.Y - topLeft.Y) { }
        public int X => _x;
        public int Y => _y;
        public int Width => _width;
        public int Height => _height;
        public int Right => _x + _width;
        public int Bottom => _y + _height;
        public PixelPoint Position => new(_x, _y);
        public PixelSize Size => new(_width, _height);
        public PixelPoint TopLeft => new(_x, _y);
        public PixelPoint TopRight => new(Right, _y);
        public PixelPoint BottomLeft => new(_x, Bottom);
        public PixelPoint BottomRight => new(Right, Bottom);
        public PixelPoint Center => new(_x + (_width / 2), _y + (_height / 2));

        public PixelRect CenterRect(PixelRect rect) => new(_x + ((_width - rect._width) / 2), _y + ((_height - rect._height) / 2), rect._width, rect._height);
        public bool Contains(PixelPoint p) => p.X >= _x && p.X <= Right && p.Y >= _y && p.Y <= Bottom;
        public bool Contains(PixelRect r) => Contains(r.TopLeft) && Contains(r.BottomRight);
        public bool ContainsExclusive(PixelPoint p) => p.X >= _x && p.X < Right && p.Y >= _y && p.Y < Bottom;
        public PixelRect Intersect(PixelRect rect)
        {
            var newLeft = rect._x > _x ? rect._x : _x;
            var newTop = rect._y > _y ? rect._y : _y;
            var newRight = rect.Right < Right ? rect.Right : Right;
            var newBottom = rect.Bottom < Bottom ? rect.Bottom : Bottom;
            return newRight > newLeft && newBottom > newTop ? new(newLeft, newTop, newRight - newLeft, newBottom - newTop) : default;
        }
        public bool Intersects(PixelRect rect) => rect._x < Right && _x < rect.Right && rect._y < Bottom && _y < rect.Bottom;
        public PixelRect Translate(PixelVector offset) => new(_x + offset.X, _y + offset.Y, _width, _height);
        public PixelRect Union(PixelRect rect)
        {
            if (_width == 0 && _height == 0) return rect;
            if (rect._width == 0 && rect._height == 0) return this;
            var x1 = Math.Min(_x, rect._x);
            var x2 = Math.Max(Right, rect.Right);
            var y1 = Math.Min(_y, rect._y);
            var y2 = Math.Max(Bottom, rect.Bottom);
            return new(new PixelPoint(x1, y1), new PixelPoint(x2, y2));
        }
        public PixelRect WithX(int x) => new(x, _y, _width, _height);
        public PixelRect WithY(int y) => new(_x, y, _width, _height);
        public PixelRect WithWidth(int width) => new(_x, _y, width, _height);
        public PixelRect WithHeight(int height) => new(_x, _y, _width, height);
        public Rect ToRect(double scale) => new(Position.ToPoint(scale), Size.ToSize(scale));
        public Rect ToRect(Vector scale) => new(Position.ToPoint(scale), Size.ToSize(scale));
        public Rect ToRectWithDpi(double dpi) => new(Position.ToPointWithDpi(dpi), Size.ToSizeWithDpi(dpi));
        public Rect ToRectWithDpi(Vector dpi) => new(Position.ToPointWithDpi(dpi), Size.ToSizeWithDpi(dpi));

        private static PixelPoint FromPointCeiling(Point point, Vector scale)
            => new((int)Math.Ceiling(point.X * scale.X), (int)Math.Ceiling(point.Y * scale.Y));

        public static PixelRect FromRect(Rect rect, double scale)
            => new(PixelPoint.FromPoint(rect.Position, scale), FromPointCeiling(rect.BottomRight, new Vector(scale, scale)));
        public static PixelRect FromRect(Rect rect, Vector scale)
            => new(PixelPoint.FromPoint(rect.Position, scale), FromPointCeiling(rect.BottomRight, scale));
        public static PixelRect FromRectWithDpi(Rect rect, double dpi)
            => new(PixelPoint.FromPointWithDpi(rect.Position, dpi), FromPointCeiling(rect.BottomRight, new Vector(dpi / 96.0, dpi / 96.0)));
        public static PixelRect FromRectWithDpi(Rect rect, Vector dpi)
            => new(PixelPoint.FromPointWithDpi(rect.Position, dpi), FromPointCeiling(rect.BottomRight, dpi / 96.0));

        public static PixelRect Parse(string s)
        {
            var parts = s.Split(new[] { ',', ' ' }, StringSplitOptions.RemoveEmptyEntries);
            if (parts.Length != 4) throw new FormatException($"Invalid PixelRect: '{s}'");
            return new(int.Parse(parts[0], CultureInfo.InvariantCulture), int.Parse(parts[1], CultureInfo.InvariantCulture),
                int.Parse(parts[2], CultureInfo.InvariantCulture), int.Parse(parts[3], CultureInfo.InvariantCulture));
        }

        public bool Equals(PixelRect other) => _x == other._x && _y == other._y && _width == other._width && _height == other._height;
        public override bool Equals(object? obj) => obj is PixelRect r && Equals(r);
        public override int GetHashCode() => HashCode.Combine(_x, _y, _width, _height);
        public override string ToString() => $"{_x}, {_y}, {_width}, {_height}";
        public static bool operator ==(PixelRect left, PixelRect right) => left.Equals(right);
        public static bool operator !=(PixelRect left, PixelRect right) => !left.Equals(right);
    }

    public readonly partial struct RelativeRect
    {
        public static readonly RelativeRect Fill = new(0, 0, 1, 1, RelativeUnit.Relative);
        private readonly Rect _rect;
        private readonly RelativeUnit _unit;

        public RelativeRect(Rect rect, RelativeUnit unit) { _rect = rect; _unit = unit; }
        public RelativeRect(Size size, RelativeUnit unit) : this(new Rect(size), unit) { }
        public RelativeRect(Point position, Size size, RelativeUnit unit) : this(new Rect(position, size), unit) { }
        public RelativeRect(Point topLeft, Point bottomRight, RelativeUnit unit) : this(new Rect(topLeft, bottomRight), unit) { }
        public RelativeRect(double x, double y, double width, double height, RelativeUnit unit) : this(new Rect(x, y, width, height), unit) { }

        public Rect Rect => _rect;
        public RelativeUnit Unit => _unit;

        public Rect ToPixels(Size size) => _unit == RelativeUnit.Absolute
            ? _rect
            : new Rect(_rect.X * size.Width, _rect.Y * size.Height, _rect.Width * size.Width, _rect.Height * size.Height);

        public Rect ToPixels(Rect boundingBox) => _unit == RelativeUnit.Absolute
            ? _rect
            : new Rect(boundingBox.X + _rect.X * boundingBox.Width, boundingBox.Y + _rect.Y * boundingBox.Height,
                _rect.Width * boundingBox.Width, _rect.Height * boundingBox.Height);

        public static RelativeRect Parse(string s)
        {
            if (string.IsNullOrWhiteSpace(s)) throw new FormatException("Invalid RelativeRect.");
            var parts = s.Split(new[] { ',', ' ' }, StringSplitOptions.RemoveEmptyEntries);
            if (parts.Length != 4) throw new FormatException($"Invalid RelativeRect: '{s}'");
            int relCount = 0;
            var vals = new double[4];
            for (int i = 0; i < 4; i++)
            {
                var p = parts[i].Trim();
                if (p.EndsWith('%'))
                {
                    relCount++;
                    vals[i] = double.Parse(p[..^1], CultureInfo.InvariantCulture) / 100.0;
                }
                else
                {
                    vals[i] = double.Parse(p, CultureInfo.InvariantCulture);
                }
            }
            if (relCount != 0 && relCount != 4)
                throw new FormatException("If one coordinate is relative, all must be.");
            return new RelativeRect(vals[0], vals[1], vals[2], vals[3], relCount == 4 ? RelativeUnit.Relative : RelativeUnit.Absolute);
        }

        public bool Equals(RelativeRect p) => _rect.Equals(p._rect) && _unit == p._unit;
        public override bool Equals(object? obj) => obj is RelativeRect other && Equals(other);
        public override int GetHashCode() => HashCode.Combine(_rect, _unit);
        public static bool operator ==(RelativeRect left, RelativeRect right) => left.Equals(right);
        public static bool operator !=(RelativeRect left, RelativeRect right) => !left.Equals(right);
    }

    public partial struct RelativeScalar
    {
        public static RelativeScalar Beginning { get; } = new(0.0, RelativeUnit.Relative);
        public static RelativeScalar Middle { get; } = new(0.5, RelativeUnit.Relative);
        public static RelativeScalar End { get; } = new(1.0, RelativeUnit.Relative);

        public RelativeScalar(double scalar, RelativeUnit unit)
        {
            Scalar = scalar;
            Unit = unit;
        }

        public double Scalar { get; }
        public RelativeUnit Unit { get; }

        public double ToValue(double size) => Unit == RelativeUnit.Absolute ? Scalar : Scalar * size;

        public static RelativeScalar Parse(string s)
        {
            var t = s.Trim();
            if (t.EndsWith('%'))
                return new(double.Parse(t[..^1], CultureInfo.InvariantCulture) / 100.0, RelativeUnit.Relative);
            return new(double.Parse(t, CultureInfo.InvariantCulture), RelativeUnit.Absolute);
        }

        public bool Equals(RelativeScalar other) => Scalar.Equals(other.Scalar) && Unit == other.Unit;
        public override bool Equals(object? obj) => obj is RelativeScalar other && Equals(other);
        public override int GetHashCode() => HashCode.Combine(Scalar, Unit);
        public override string ToString() => Unit == RelativeUnit.Relative
            ? string.Format(CultureInfo.InvariantCulture, "{0}%", Scalar * 100.0)
            : Scalar.ToString(CultureInfo.InvariantCulture);
        public static bool operator ==(RelativeScalar left, RelativeScalar right) => left.Equals(right);
        public static bool operator !=(RelativeScalar left, RelativeScalar right) => !left.Equals(right);
    }

    public readonly partial struct Matrix
    {
        public partial struct Decomposed : IEquatable<Decomposed>
        {
            public double Angle;
            public Vector Scale;
            public Vector Skew;
            public Vector Translate;

            public bool Equals(Decomposed other) =>
                Angle.Equals(other.Angle) && Scale.Equals(other.Scale) && Skew.Equals(other.Skew) && Translate.Equals(other.Translate);
            public override bool Equals(object? obj) => obj is Decomposed other && Equals(other);
            public override int GetHashCode() => HashCode.Combine(Angle, Scale, Skew, Translate);
            public override string ToString() => $"Translate={Translate}, Scale={Scale}, Skew={Skew}, Angle={Angle}";
            public static bool operator ==(Decomposed left, Decomposed right) => left.Equals(right);
            public static bool operator !=(Decomposed left, Decomposed right) => !left.Equals(right);
        }

        private readonly double _m11, _m12, _m13, _m21, _m22, _m23, _m31, _m32, _m33;
        public Matrix(double scaleX, double skewY, double skewX, double scaleY, double offsetX, double offsetY)
            : this(scaleX, skewY, 0, skewX, scaleY, 0, offsetX, offsetY, 1) { }
        public Matrix(double m11, double m12, double m13, double m21, double m22, double m23, double m31, double m32, double m33)
        {
            _m11 = m11; _m12 = m12; _m13 = m13;
            _m21 = m21; _m22 = m22; _m23 = m23;
            _m31 = m31; _m32 = m32; _m33 = m33;
        }
        public static Matrix Identity => new(1, 0, 0, 0, 1, 0, 0, 0, 1);
        public double M11 => _m11;
        public double M12 => _m12;
        public double M13 => _m13;
        public double M21 => _m21;
        public double M22 => _m22;
        public double M23 => _m23;
        public double M31 => _m31;
        public double M32 => _m32;
        public double M33 => _m33;
        public bool IsIdentity => Equals(Identity);
        public bool HasInverse => Math.Abs(GetDeterminant()) > 2.2204460492503131e-16 * 10.0;
        public bool ContainsPerspective() => _m13 != 0 || _m23 != 0 || _m33 != 1;

        public double GetDeterminant() =>
            _m11 * (_m33 * _m22 - _m32 * _m23) -
            _m21 * (_m33 * _m12 - _m32 * _m13) +
            _m31 * (_m23 * _m12 - _m22 * _m13);

        public static Matrix CreateTranslation(double xPosition, double yPosition) => new(1, 0, 0, 1, xPosition, yPosition);
        public static Matrix CreateTranslation(Vector position) => CreateTranslation(position.X, position.Y);
        public static Matrix CreateScale(double xScale, double yScale) => new(xScale, 0, 0, yScale, 0, 0);
        public static Matrix CreateScale(Vector scales) => CreateScale(scales.X, scales.Y);
        public static Matrix CreateRotation(double radians)
        {
            var c = Math.Cos(radians);
            var s = Math.Sin(radians);
            return new(c, s, -s, c, 0, 0);
        }
        public static Matrix CreateRotation(double radians, Point center) =>
            CreateTranslation(-center.X, -center.Y) * CreateRotation(radians) * CreateTranslation(center.X, center.Y);
        public static Matrix CreateSkew(double xAngle, double yAngle) =>
            new(1, Math.Tan(yAngle), Math.Tan(xAngle), 1, 0, 0);
        public static double ToRadians(double angle) => angle * (Math.PI / 180.0);

        public Matrix Append(Matrix value) => this * value;
        public Matrix Prepend(Matrix value) => value * this;

        public bool TryInvert(out Matrix inverted)
        {
            var d = GetDeterminant();
            if (Math.Abs(d) <= 2.2204460492503131e-16 * 10.0)
            {
                inverted = default;
                return false;
            }
            var invdet = 1.0 / d;
            inverted = new Matrix(
                (_m33 * _m22 - _m32 * _m23) * invdet,
                -(_m33 * _m12 - _m32 * _m13) * invdet,
                (_m23 * _m12 - _m22 * _m13) * invdet,
                -(_m33 * _m21 - _m31 * _m23) * invdet,
                (_m33 * _m11 - _m31 * _m13) * invdet,
                -(_m23 * _m11 - _m21 * _m13) * invdet,
                (_m32 * _m21 - _m31 * _m22) * invdet,
                -(_m32 * _m11 - _m31 * _m12) * invdet,
                (_m22 * _m11 - _m21 * _m12) * invdet);
            return true;
        }

        public Matrix Invert()
        {
            if (!TryInvert(out var inv))
                throw new InvalidOperationException("Transform is not invertible.");
            return inv;
        }

        public static Matrix Parse(string s)
        {
            if (string.IsNullOrWhiteSpace(s)) throw new FormatException("Invalid Matrix.");
            var parts = s.Split(new[] { ',', ' ', '\t', '\r', '\n' }, StringSplitOptions.RemoveEmptyEntries);
            if (parts.Length == 6)
            {
                return new Matrix(
                    double.Parse(parts[0], CultureInfo.InvariantCulture),
                    double.Parse(parts[1], CultureInfo.InvariantCulture),
                    double.Parse(parts[2], CultureInfo.InvariantCulture),
                    double.Parse(parts[3], CultureInfo.InvariantCulture),
                    double.Parse(parts[4], CultureInfo.InvariantCulture),
                    double.Parse(parts[5], CultureInfo.InvariantCulture));
            }
            if (parts.Length == 9)
            {
                return new Matrix(
                    double.Parse(parts[0], CultureInfo.InvariantCulture),
                    double.Parse(parts[1], CultureInfo.InvariantCulture),
                    double.Parse(parts[2], CultureInfo.InvariantCulture),
                    double.Parse(parts[3], CultureInfo.InvariantCulture),
                    double.Parse(parts[4], CultureInfo.InvariantCulture),
                    double.Parse(parts[5], CultureInfo.InvariantCulture),
                    double.Parse(parts[6], CultureInfo.InvariantCulture),
                    double.Parse(parts[7], CultureInfo.InvariantCulture),
                    double.Parse(parts[8], CultureInfo.InvariantCulture));
            }
            throw new FormatException($"Invalid Matrix: '{s}'");
        }

        public static bool TryDecomposeTransform(Matrix matrix, out Decomposed decomposed)
        {
            decomposed = default;
            var determinant = matrix.GetDeterminant();
            if (Math.Abs(determinant) <= 2.2204460492503131e-16 * 10.0 || matrix.ContainsPerspective())
                return false;

            var m11 = matrix.M11;
            var m21 = matrix.M21;
            var m12 = matrix.M12;
            var m22 = matrix.M22;

            decomposed.Translate = new Vector(matrix.M31, matrix.M32);

            var scaleX = 1d;
            var scaleY = 1d;
            if (determinant < 0)
            {
                if (m11 < m22) scaleX *= -1d;
                else scaleY *= -1d;
            }

            scaleX *= Math.Sqrt(m11 * m11 + m12 * m12);
            m11 /= scaleX;
            m12 /= scaleX;

            double scaledShear = m11 * m21 + m12 * m22;
            m21 -= m11 * scaledShear;
            m22 -= m12 * scaledShear;

            scaleY *= Math.Sqrt(m21 * m21 + m22 * m22);

            decomposed.Scale = new Vector(scaleX, scaleY);
            decomposed.Skew = new Vector(scaledShear / scaleY, 0d);
            decomposed.Angle = Math.Atan2(m12, m11);
            return true;
        }

        public Point Transform(Point p) => p.Transform(this);
        public bool Equals(Matrix other) => _m11 == other._m11 && _m12 == other._m12 && _m13 == other._m13 && _m21 == other._m21 && _m22 == other._m22 && _m23 == other._m23 && _m31 == other._m31 && _m32 == other._m32 && _m33 == other._m33;
        public override bool Equals(object? obj) => obj is Matrix m && Equals(m);
        public override int GetHashCode() => HashCode.Combine(_m11, _m12, _m21, _m22, _m31, _m32);
        public override string ToString()
        {
            var ci = CultureInfo.CurrentCulture;
            if (ContainsPerspective())
                return string.Format(ci, "{{ {{M11:{0} M12:{1} M13:{2}}} {{M21:{3} M22:{4} M23:{5}}} {{M31:{6} M32:{7} M33:{8}}} }}",
                    _m11, _m12, _m13, _m21, _m22, _m23, _m31, _m32, _m33);
            return string.Format(ci, "{{ {{M11:{0} M12:{1}}} {{M21:{2} M22:{3}}} {{M31:{4} M32:{5}}} }}",
                _m11, _m12, _m21, _m22, _m31, _m32);
        }
        public static Matrix operator -(Matrix value) => value.Invert();
        public static Matrix operator *(Matrix value1, Matrix value2) => new(
            value1._m11 * value2._m11 + value1._m12 * value2._m21 + value1._m13 * value2._m31,
            value1._m11 * value2._m12 + value1._m12 * value2._m22 + value1._m13 * value2._m32,
            value1._m11 * value2._m13 + value1._m12 * value2._m23 + value1._m13 * value2._m33,
            value1._m21 * value2._m11 + value1._m22 * value2._m21 + value1._m23 * value2._m31,
            value1._m21 * value2._m12 + value1._m22 * value2._m22 + value1._m23 * value2._m32,
            value1._m21 * value2._m13 + value1._m22 * value2._m23 + value1._m23 * value2._m33,
            value1._m31 * value2._m11 + value1._m32 * value2._m21 + value1._m33 * value2._m31,
            value1._m31 * value2._m12 + value1._m32 * value2._m22 + value1._m33 * value2._m32,
            value1._m31 * value2._m13 + value1._m32 * value2._m23 + value1._m33 * value2._m33);
        public static bool operator ==(Matrix value1, Matrix value2) => value1.Equals(value2);
        public static bool operator !=(Matrix value1, Matrix value2) => !value1.Equals(value2);
    }
}

namespace Avalonia.Media
{
    public readonly partial struct Color
    {
        private readonly byte _a, _r, _g, _b;

        public Color(byte a, byte r, byte g, byte b) { _a = a; _r = r; _g = g; _b = b; }
        public byte A => _a;
        public byte R => _r;
        public byte G => _g;
        public byte B => _b;

        public static Color FromArgb(byte a, byte r, byte g, byte b) => new(a, r, g, b);
        public static Color FromRgb(byte r, byte g, byte b) => new(255, r, g, b);
        public static Color FromUInt32(uint value) => new((byte)(value >> 24), (byte)(value >> 16), (byte)(value >> 8), (byte)value);
        public uint ToUInt32() => ((uint)_a << 24) | ((uint)_r << 16) | ((uint)_g << 8) | _b;

        public static Color Parse(string s)
        {
            if (s is null) throw new ArgumentNullException(nameof(s));
            if (TryParse(s, out var c)) return c;
            throw new FormatException($"Invalid Color: '{s}'");
        }
        public static Color Parse(ReadOnlySpan<char> s) => Parse(s.ToString());
        public static bool TryParse(ReadOnlySpan<char> s, out Color color) => TryParse(s.ToString(), out color);

        internal static bool TryParseCssComponent(string raw, double maxVal, out double value)
        {
            value = 0;
            var s = raw.Trim();
            if (s.Length == 0) return false;
            if (s[^1] == '%')
            {
                if (!double.TryParse(s[..^1], NumberStyles.Float, CultureInfo.InvariantCulture, out var pct))
                    return false;
                value = Math.Clamp(pct / 100.0, 0.0, 1.0) * maxVal;
                return true;
            }
            if (!double.TryParse(s, NumberStyles.Float, CultureInfo.InvariantCulture, out var num))
                return false;
            value = Math.Clamp(num, 0.0, maxVal);
            return true;
        }

        internal static bool TryParseHue(string raw, out double hue)
        {
            hue = 0;
            var s = raw.Trim().ToLowerInvariant();
            if (s.Length == 0) return false;
            double mult = 1.0;
            if (s.EndsWith("deg")) s = s[..^3];
            else if (s.EndsWith("grad")) { s = s[..^4]; mult = 0.9; }
            else if (s.EndsWith("rad")) { s = s[..^3]; mult = 180.0 / Math.PI; }
            else if (s.EndsWith("turn")) { s = s[..^4]; mult = 360.0; }
            else if (s.EndsWith("%")) { s = s[..^1]; mult = 3.6; }
            if (!double.TryParse(s, NumberStyles.Float, CultureInfo.InvariantCulture, out var val))
                return false;
            val *= mult;
            val = Math.Clamp(val, 0.0, 360.0);
            if (val == 360.0) val = 0.0;
            hue = val;
            return true;
        }

        internal static bool TrySplitFunctional(string s, string prefix, out string[] parts, bool allowSlash = true)
        {
            parts = Array.Empty<string>();
            if (!s.StartsWith(prefix + "(", StringComparison.OrdinalIgnoreCase) || !s.EndsWith(")"))
                return false;
            var inner = s[(prefix.Length + 1)..^1].Trim();
            if (inner.Length == 0) return false;
            if (inner.Contains(','))
            {
                parts = inner.Split(',');
                return true;
            }
            if (allowSlash && inner.Contains('/'))
            {
                var slash = inner.Split('/');
                if (slash.Length != 2) return false;
                var left = slash[0].Split(new[] { ' ', '\t' }, StringSplitOptions.RemoveEmptyEntries);
                var right = slash[1].Trim();
                parts = new string[left.Length + 1];
                Array.Copy(left, parts, left.Length);
                parts[^1] = right;
                return true;
            }
            parts = inner.Split(new[] { ' ', '\t' }, StringSplitOptions.RemoveEmptyEntries);
            return true;
        }

        public static bool TryParse(string? s, out Color color)
        {
            color = default;
            if (string.IsNullOrWhiteSpace(s)) return false;
            var t = s.Trim();
            if (t[0] == '#')
            {
                var hex = t[1..];
                if (hex.Length == 3)
                {
                    if (byte.TryParse($"{hex[0]}{hex[0]}", NumberStyles.HexNumber, null, out var r)
                        && byte.TryParse($"{hex[1]}{hex[1]}", NumberStyles.HexNumber, null, out var g)
                        && byte.TryParse($"{hex[2]}{hex[2]}", NumberStyles.HexNumber, null, out var b))
                    {
                        color = new(255, r, g, b);
                        return true;
                    }
                }
                else if (hex.Length == 4)
                {
                    if (byte.TryParse($"{hex[0]}{hex[0]}", NumberStyles.HexNumber, null, out var a)
                        && byte.TryParse($"{hex[1]}{hex[1]}", NumberStyles.HexNumber, null, out var r)
                        && byte.TryParse($"{hex[2]}{hex[2]}", NumberStyles.HexNumber, null, out var g)
                        && byte.TryParse($"{hex[3]}{hex[3]}", NumberStyles.HexNumber, null, out var b))
                    {
                        color = new(a, r, g, b);
                        return true;
                    }
                }
                else if (hex.Length == 6 && uint.TryParse(hex, NumberStyles.HexNumber, null, out var rgb))
                {
                    color = FromUInt32(0xFF000000u | rgb);
                    return true;
                }
                else if (hex.Length == 8 && uint.TryParse(hex, NumberStyles.HexNumber, null, out var argb))
                {
                    color = FromUInt32(argb);
                    return true;
                }
                return false;
            }
            if (TrySplitFunctional(t, "rgb", out var rgbParts) || TrySplitFunctional(t, "rgba", out rgbParts))
            {
                bool hasAlpha = t.StartsWith("rgba", StringComparison.OrdinalIgnoreCase);
                if (rgbParts.Length == 3 && !hasAlpha || rgbParts.Length == 4)
                {
                    if (TryParseCssComponent(rgbParts[0], 255.0, out var r)
                        && TryParseCssComponent(rgbParts[1], 255.0, out var g)
                        && TryParseCssComponent(rgbParts[2], 255.0, out var b))
                    {
                        double a = 255.0;
                        if (rgbParts.Length == 4)
                        {
                            if (!TryParseCssComponent(rgbParts[3], 1.0, out var af)) return false;
                            a = af * 255.0;
                        }
                        color = FromArgb((byte)Math.Round(a), (byte)Math.Round(r), (byte)Math.Round(g), (byte)Math.Round(b));
                        return true;
                    }
                }
                return false;
            }
            if (HslColor.TryParse(t, out var hsl))
            {
                color = hsl.ToRgb();
                return true;
            }
            if (HsvColor.TryParse(t, out var hsv))
            {
                color = hsv.ToRgb();
                return true;
            }
            if (Colors.TryGetNamed(t, out var named))
            {
                color = named;
                return true;
            }
            return false;
        }

        public HslColor ToHsl() => ToHsl(_r, _g, _b, _a);
        public static HslColor ToHsl(byte red, byte green, byte blue, byte alpha = 255)
        {
            double r = red / 255.0, g = green / 255.0, b = blue / 255.0;
            double max = Math.Max(r, Math.Max(g, b)), min = Math.Min(r, Math.Min(g, b));
            double l = (max + min) * 0.5;
            double h = 0, s = 0;
            if (max != min)
            {
                double d = max - min;
                s = l > 0.5 ? d / (2.0 - max - min) : d / (max + min);
                if (max == r) h = (g - b) / d + (g < b ? 6 : 0);
                else if (max == g) h = (b - r) / d + 2;
                else h = (r - g) / d + 4;
                h *= 60.0;
            }
            return new HslColor(alpha / 255.0, h, s, l);
        }

        public HsvColor ToHsv() => ToHsv(_r, _g, _b, _a);
        public static HsvColor ToHsv(byte red, byte green, byte blue, byte alpha = 255)
        {
            double r = red / 255.0, g = green / 255.0, b = blue / 255.0;
            double max = Math.Max(r, Math.Max(g, b)), min = Math.Min(r, Math.Min(g, b));
            double d = max - min;
            double h = 0, s = max == 0 ? 0 : d / max, v = max;
            if (d != 0)
            {
                if (max == r) h = (g - b) / d + (g < b ? 6 : 0);
                else if (max == g) h = (b - r) / d + 2;
                else h = (r - g) / d + 4;
                h *= 60.0;
            }
            return new HsvColor(alpha / 255.0, h, s, v);
        }

        public bool Equals(Color other) => _a == other._a && _r == other._r && _g == other._g && _b == other._b;
        public override bool Equals(object? obj) => obj is Color c && Equals(c);
        public override int GetHashCode() => (int)ToUInt32();
        public override string ToString()
        {
            if (Colors.TryGetName(this, out var name))
                return name;
            return $"#{_a:x2}{_r:x2}{_g:x2}{_b:x2}";
        }

        private string FormatRgbCss(bool includeAlpha = true)
        {
            if (includeAlpha)
                return string.Format(CultureInfo.InvariantCulture, "rgba({0}, {1}, {2}, {3:F2})", _r, _g, _b, _a / 255.0);
            return string.Format(CultureInfo.InvariantCulture, "rgb({0}, {1}, {2})", _r, _g, _b);
        }

        private string FormatRgbPercentCss(bool includeAlpha = true)
        {
            int rPct = (int)Math.Round(_r / 255.0 * 100.0);
            int gPct = (int)Math.Round(_g / 255.0 * 100.0);
            int bPct = (int)Math.Round(_b / 255.0 * 100.0);
            if (includeAlpha)
            {
                int aPct = (int)Math.Round(_a / 255.0 * 100.0);
                return string.Format(CultureInfo.InvariantCulture, "rgba({0}%, {1}%, {2}%, {3}%)", rPct, gPct, bPct, aPct);
            }
            return string.Format(CultureInfo.InvariantCulture, "rgb({0}%, {1}%, {2}%)", rPct, gPct, bPct);
        }

        public string ToString(string? format, IFormatProvider? formatProvider)
        {
            if (string.IsNullOrEmpty(format)) return ToString();
            return format switch
            {
                "X" => $"#{_a:X2}{_r:X2}{_g:X2}{_b:X2}",
                "x" => $"#{_r:X2}{_g:X2}{_b:X2}",
                "H" => $"#{_r:X2}{_g:X2}{_b:X2}{_a:X2}",
                "R" => FormatRgbCss(true),
                "r" => FormatRgbCss(false),
                "R%" => FormatRgbPercentCss(true),
                "r%" => FormatRgbPercentCss(false),
                "L" or "l" or "L%" or "l%" => ToHsl().ToString(format, formatProvider),
                "V" or "v" or "V%" or "v%" => ToHsv().ToString(format, formatProvider),
                _ => throw new FormatException($"Format string '{format}' is not supported.")
            };
        }

        public static bool operator ==(Color left, Color right) => left.Equals(right);
        public static bool operator !=(Color left, Color right) => !left.Equals(right);
    }

    public readonly partial struct HslColor
    {
        private readonly double _a, _h, _s, _l;
        public HslColor(double a, double h, double s, double l)
        {
            _a = Math.Clamp(a, 0.0, 1.0);
            _h = Math.Clamp(h, 0.0, 360.0);
            _s = Math.Clamp(s, 0.0, 1.0);
            _l = Math.Clamp(l, 0.0, 1.0);
        }
        public HslColor(Color color) { var x = color.ToHsl(); _a = x._a; _h = x._h; _s = x._s; _l = x._l; }
        public double A => _a;
        public double H => _h;
        public double S => _s;
        public double L => _l;

        public static HslColor FromAhsl(double a, double h, double s, double l) => new(a, h, s, l);
        public static HslColor FromHsl(double h, double s, double l) => new(1.0, h, s, l);

        public Color ToRgb() => ToRgb(_h, _s, _l, _a);
        public static Color ToRgb(double hue, double saturation, double lightness, double alpha = 1d)
        {
            double h = Math.Clamp(hue, 0.0, 360.0);
            double s = Math.Clamp(saturation, 0.0, 1.0);
            double l = Math.Clamp(lightness, 0.0, 1.0);
            double a = Math.Clamp(alpha, 0.0, 1.0);
            double c = (1.0 - Math.Abs(2.0 * l - 1.0)) * s;
            double x = c * (1.0 - Math.Abs(((h / 60.0) % 2.0) - 1.0));
            double m = l - c * 0.5;
            double r, g, b;
            if (h < 60) { r = c; g = x; b = 0; }
            else if (h < 120) { r = x; g = c; b = 0; }
            else if (h < 180) { r = 0; g = c; b = x; }
            else if (h < 240) { r = 0; g = x; b = c; }
            else if (h < 300) { r = x; g = 0; b = c; }
            else { r = c; g = 0; b = x; }
            return Color.FromArgb((byte)Math.Round(a * 255.0),
                (byte)Math.Round(Math.Clamp(r + m, 0, 1) * 255.0),
                (byte)Math.Round(Math.Clamp(g + m, 0, 1) * 255.0),
                (byte)Math.Round(Math.Clamp(b + m, 0, 1) * 255.0));
        }

        public HsvColor ToHsv() => ToHsv(_h, _s, _l, _a);
        public static HsvColor ToHsv(double hue, double saturation, double lightness, double alpha = 1d)
        {
            double v = lightness + saturation * Math.Min(lightness, 1.0 - lightness);
            double s = v == 0 ? 0 : 2.0 * (1.0 - lightness / v);
            return new HsvColor(alpha, hue, s, v);
        }

        public static HslColor Parse(string s)
        {
            if (s is null) throw new ArgumentNullException(nameof(s));
            if (TryParse(s, out var c)) return c;
            throw new FormatException($"Invalid HslColor: '{s}'");
        }

        public static bool TryParse(string? s, out HslColor hslColor)
        {
            hslColor = default;
            if (string.IsNullOrWhiteSpace(s)) return false;
            var t = s.Trim();
            bool isHsla = t.StartsWith("hsla(", StringComparison.OrdinalIgnoreCase);
            if (!Color.TrySplitFunctional(t, isHsla ? "hsla" : "hsl", out var parts)) return false;
            if ((isHsla && parts.Length != 4) || (!isHsla && parts.Length != 3 && parts.Length != 4)) return false;
            if (!Color.TryParseHue(parts[0], out var h)) return false;
            if (!Color.TryParseCssComponent(parts[1], 1.0, out var sat)) return false;
            if (!Color.TryParseCssComponent(parts[2], 1.0, out var l)) return false;
            double a = 1.0;
            if (parts.Length == 4 && !Color.TryParseCssComponent(parts[3], 1.0, out a)) return false;
            hslColor = new HslColor(a, h, sat, l);
            return true;
        }

        private string FormatHslCss(bool includeAlpha = true)
        {
            int hDeg = (int)Math.Round(_h);
            int sPct = (int)Math.Round(_s * 100.0);
            int lPct = (int)Math.Round(_l * 100.0);
            if (includeAlpha)
                return string.Format(CultureInfo.InvariantCulture, "hsla({0}, {1}%, {2}%, {3:F2})", hDeg, sPct, lPct, _a);
            return string.Format(CultureInfo.InvariantCulture, "hsl({0}, {1}%, {2}%)", hDeg, sPct, lPct);
        }

        private string FormatHslPercentCss(bool includeAlpha = true)
        {
            int hPct = (int)Math.Round(_h / 360.0 * 100.0);
            int sPct = (int)Math.Round(_s * 100.0);
            int lPct = (int)Math.Round(_l * 100.0);
            if (includeAlpha)
            {
                int aPct = (int)Math.Round(_a * 100.0);
                return string.Format(CultureInfo.InvariantCulture, "hsla({0}%, {1}%, {2}%, {3}%)", hPct, sPct, lPct, aPct);
            }
            return string.Format(CultureInfo.InvariantCulture, "hsl({0}%, {1}%, {2}%)", hPct, sPct, lPct);
        }

        public override string ToString() =>
            string.Format(CultureInfo.InvariantCulture, "hsla({0}, {1}, {2}, {3})", _h, _s, _l, _a);

        public string ToString(string? format, IFormatProvider? formatProvider)
        {
            if (string.IsNullOrEmpty(format)) return ToString();
            return format switch
            {
                "X" or "x" or "H" or "R" or "r" or "R%" or "r%" => ToRgb().ToString(format, formatProvider),
                "L" => FormatHslCss(true),
                "l" => FormatHslCss(false),
                "L%" => FormatHslPercentCss(true),
                "l%" => FormatHslPercentCss(false),
                "V" or "v" or "V%" or "v%" => ToHsv().ToString(format, formatProvider),
                _ => throw new FormatException($"Format string '{format}' is not supported.")
            };
        }

        public bool Equals(HslColor other) => _a == other._a && _h == other._h && _s == other._s && _l == other._l;
        public override bool Equals(object? obj) => obj is HslColor other && Equals(other);
        public override int GetHashCode() => HashCode.Combine(_a, _h, _s, _l);
        public static bool operator ==(HslColor left, HslColor right) => left.Equals(right);
        public static bool operator !=(HslColor left, HslColor right) => !left.Equals(right);
        public static explicit operator Color(HslColor hslColor) => hslColor.ToRgb();
    }

    public readonly partial struct HsvColor
    {
        private readonly double _a, _h, _s, _v;
        public HsvColor(double a, double h, double s, double v)
        {
            _a = Math.Clamp(a, 0.0, 1.0);
            _h = Math.Clamp(h, 0.0, 360.0);
            _s = Math.Clamp(s, 0.0, 1.0);
            _v = Math.Clamp(v, 0.0, 1.0);
        }
        public HsvColor(Color color) { var x = color.ToHsv(); _a = x._a; _h = x._h; _s = x._s; _v = x._v; }
        public double A => _a;
        public double H => _h;
        public double S => _s;
        public double V => _v;

        public static HsvColor FromAhsv(double a, double h, double s, double v) => new(a, h, s, v);
        public static HsvColor FromHsv(double h, double s, double v) => new(1.0, h, s, v);

        public Color ToRgb() => ToRgb(_h, _s, _v, _a);
        public static Color ToRgb(double hue, double saturation, double value, double alpha = 1d)
        {
            double h = Math.Clamp(hue, 0.0, 360.0);
            double s = Math.Clamp(saturation, 0.0, 1.0);
            double v = Math.Clamp(value, 0.0, 1.0);
            double a = Math.Clamp(alpha, 0.0, 1.0);
            double c = v * s;
            double x = c * (1.0 - Math.Abs(((h / 60.0) % 2.0) - 1.0));
            double m = v - c;
            double r, g, b;
            if (h < 60) { r = c; g = x; b = 0; }
            else if (h < 120) { r = x; g = c; b = 0; }
            else if (h < 180) { r = 0; g = c; b = x; }
            else if (h < 240) { r = 0; g = x; b = c; }
            else if (h < 300) { r = x; g = 0; b = c; }
            else { r = c; g = 0; b = x; }
            return Color.FromArgb((byte)Math.Round(a * 255.0),
                (byte)Math.Round(Math.Clamp(r + m, 0, 1) * 255.0),
                (byte)Math.Round(Math.Clamp(g + m, 0, 1) * 255.0),
                (byte)Math.Round(Math.Clamp(b + m, 0, 1) * 255.0));
        }

        public HslColor ToHsl() => ToHsl(_h, _s, _v, _a);
        public static HslColor ToHsl(double hue, double saturation, double value, double alpha = 1d)
        {
            double l = value * (1.0 - saturation * 0.5);
            double s = (l == 0 || l == 1) ? 0 : (value - l) / Math.Min(l, 1.0 - l);
            return new HslColor(alpha, hue, s, l);
        }

        public static HsvColor Parse(string s)
        {
            if (s is null) throw new ArgumentNullException(nameof(s));
            if (TryParse(s, out var c)) return c;
            throw new FormatException($"Invalid HsvColor: '{s}'");
        }

        public static bool TryParse(string? s, out HsvColor hsvColor)
        {
            hsvColor = default;
            if (string.IsNullOrWhiteSpace(s)) return false;
            var t = s.Trim();
            bool isHsva = t.StartsWith("hsva(", StringComparison.OrdinalIgnoreCase);
            if (!Color.TrySplitFunctional(t, isHsva ? "hsva" : "hsv", out var parts)) return false;
            if ((isHsva && parts.Length != 4) || (!isHsva && parts.Length != 3 && parts.Length != 4)) return false;
            if (!Color.TryParseHue(parts[0], out var h)) return false;
            if (!Color.TryParseCssComponent(parts[1], 1.0, out var sat)) return false;
            if (!Color.TryParseCssComponent(parts[2], 1.0, out var v)) return false;
            double a = 1.0;
            if (parts.Length == 4 && !Color.TryParseCssComponent(parts[3], 1.0, out a)) return false;
            hsvColor = new HsvColor(a, h, sat, v);
            return true;
        }

        private string FormatHsvCss(bool includeAlpha = true)
        {
            int hDeg = (int)Math.Round(_h);
            int sPct = (int)Math.Round(_s * 100.0);
            int vPct = (int)Math.Round(_v * 100.0);
            if (includeAlpha)
                return string.Format(CultureInfo.InvariantCulture, "hsva({0}, {1}%, {2}%, {3:F2})", hDeg, sPct, vPct, _a);
            return string.Format(CultureInfo.InvariantCulture, "hsv({0}, {1}%, {2}%)", hDeg, sPct, vPct);
        }

        private string FormatHsvPercentCss(bool includeAlpha = true)
        {
            int hPct = (int)Math.Round(_h / 360.0 * 100.0);
            int sPct = (int)Math.Round(_s * 100.0);
            int vPct = (int)Math.Round(_v * 100.0);
            if (includeAlpha)
            {
                int aPct = (int)Math.Round(_a * 100.0);
                return string.Format(CultureInfo.InvariantCulture, "hsva({0}%, {1}%, {2}%, {3}%)", hPct, sPct, vPct, aPct);
            }
            return string.Format(CultureInfo.InvariantCulture, "hsv({0}%, {1}%, {2}%)", hPct, sPct, vPct);
        }

        public override string ToString() =>
            string.Format(CultureInfo.InvariantCulture, "hsva({0}, {1}, {2}, {3})", _h, _s, _v, _a);

        public string ToString(string? format, IFormatProvider? formatProvider)
        {
            if (string.IsNullOrEmpty(format)) return ToString();
            return format switch
            {
                "X" or "x" or "H" or "R" or "r" or "R%" or "r%" => ToRgb().ToString(format, formatProvider),
                "L" or "l" or "L%" or "l%" => ToHsl().ToString(format, formatProvider),
                "V" => FormatHsvCss(true),
                "v" => FormatHsvCss(false),
                "V%" => FormatHsvPercentCss(true),
                "v%" => FormatHsvPercentCss(false),
                _ => throw new FormatException($"Format string '{format}' is not supported.")
            };
        }

        public bool Equals(HsvColor other) => _a == other._a && _h == other._h && _s == other._s && _v == other._v;
        public override bool Equals(object? obj) => obj is HsvColor other && Equals(other);
        public override int GetHashCode() => HashCode.Combine(_a, _h, _s, _v);
        public static bool operator ==(HsvColor left, HsvColor right) => left.Equals(right);
        public static bool operator !=(HsvColor left, HsvColor right) => !left.Equals(right);
        public static explicit operator Color(HsvColor hsvColor) => hsvColor.ToRgb();
    }

    public sealed partial class Colors
    {
        private static readonly Dictionary<string, Color> s_named = new(StringComparer.OrdinalIgnoreCase)
        {
            ["Transparent"] = Color.FromUInt32(0x00FFFFFF), ["AliceBlue"] = Color.FromUInt32(0xFFF0F8FF),
            ["AntiqueWhite"] = Color.FromUInt32(0xFFFAEBD7), ["Aqua"] = Color.FromUInt32(0xFF00FFFF),
            ["Aquamarine"] = Color.FromUInt32(0xFF7FFFD4), ["Azure"] = Color.FromUInt32(0xFFF0FFFF),
            ["Beige"] = Color.FromUInt32(0xFFF5F5DC), ["Bisque"] = Color.FromUInt32(0xFFFFE4C4),
            ["Black"] = Color.FromUInt32(0xFF000000), ["BlanchedAlmond"] = Color.FromUInt32(0xFFFFEBCD),
            ["Blue"] = Color.FromUInt32(0xFF0000FF), ["BlueViolet"] = Color.FromUInt32(0xFF8A2BE2),
            ["Brown"] = Color.FromUInt32(0xFFA52A2A), ["BurlyWood"] = Color.FromUInt32(0xFFDEB887),
            ["CadetBlue"] = Color.FromUInt32(0xFF5F9EA0), ["Chartreuse"] = Color.FromUInt32(0xFF7FFF00),
            ["Chocolate"] = Color.FromUInt32(0xFFD2691E), ["Coral"] = Color.FromUInt32(0xFFFF7F50),
            ["CornflowerBlue"] = Color.FromUInt32(0xFF6495ED), ["Cornsilk"] = Color.FromUInt32(0xFFFFF8DC),
            ["Crimson"] = Color.FromUInt32(0xFFDC143C), ["Cyan"] = Color.FromUInt32(0xFF00FFFF),
            ["DarkBlue"] = Color.FromUInt32(0xFF00008B), ["DarkCyan"] = Color.FromUInt32(0xFF008B8B),
            ["DarkGoldenrod"] = Color.FromUInt32(0xFFB8860B), ["DarkGray"] = Color.FromUInt32(0xFFA9A9A9),
            ["DarkGreen"] = Color.FromUInt32(0xFF006400), ["DarkKhaki"] = Color.FromUInt32(0xFFBDB76B),
            ["DarkMagenta"] = Color.FromUInt32(0xFF8B008B), ["DarkOliveGreen"] = Color.FromUInt32(0xFF556B2F),
            ["DarkOrange"] = Color.FromUInt32(0xFFFF8C00), ["DarkOrchid"] = Color.FromUInt32(0xFF9932CC),
            ["DarkRed"] = Color.FromUInt32(0xFF8B0000), ["DarkSalmon"] = Color.FromUInt32(0xFFE9967A),
            ["DarkSeaGreen"] = Color.FromUInt32(0xFF8FBC8F), ["DarkSlateBlue"] = Color.FromUInt32(0xFF483D8B),
            ["DarkSlateGray"] = Color.FromUInt32(0xFF2F4F4F), ["DarkTurquoise"] = Color.FromUInt32(0xFF00CED1),
            ["DarkViolet"] = Color.FromUInt32(0xFF9400D3), ["DeepPink"] = Color.FromUInt32(0xFFFF1493),
            ["DeepSkyBlue"] = Color.FromUInt32(0xFF00BFFF), ["DimGray"] = Color.FromUInt32(0xFF696969),
            ["DodgerBlue"] = Color.FromUInt32(0xFF1E90FF), ["Firebrick"] = Color.FromUInt32(0xFFB22222),
            ["FloralWhite"] = Color.FromUInt32(0xFFFFFAF0), ["ForestGreen"] = Color.FromUInt32(0xFF228B22),
            ["Fuchsia"] = Color.FromUInt32(0xFFFF00FF), ["Gainsboro"] = Color.FromUInt32(0xFFDCDCDC),
            ["GhostWhite"] = Color.FromUInt32(0xFFF8F8FF), ["Gold"] = Color.FromUInt32(0xFFFFD700),
            ["Goldenrod"] = Color.FromUInt32(0xFFDAA520), ["Gray"] = Color.FromUInt32(0xFF808080),
            ["Green"] = Color.FromUInt32(0xFF008000), ["GreenYellow"] = Color.FromUInt32(0xFFADFF2F),
            ["Honeydew"] = Color.FromUInt32(0xFFF0FFF0), ["HotPink"] = Color.FromUInt32(0xFFFF69B4),
            ["IndianRed"] = Color.FromUInt32(0xFFCD5C5C), ["Indigo"] = Color.FromUInt32(0xFF4B0082),
            ["Ivory"] = Color.FromUInt32(0xFFFFFFF0), ["Khaki"] = Color.FromUInt32(0xFFF0E68C),
            ["Lavender"] = Color.FromUInt32(0xFFE6E6FA), ["LavenderBlush"] = Color.FromUInt32(0xFFFFF0F5),
            ["LawnGreen"] = Color.FromUInt32(0xFF7CFC00), ["LemonChiffon"] = Color.FromUInt32(0xFFFFFACD),
            ["LightBlue"] = Color.FromUInt32(0xFFADD8E6), ["LightCoral"] = Color.FromUInt32(0xFFF08080),
            ["LightCyan"] = Color.FromUInt32(0xFFE0FFFF), ["LightGoldenrodYellow"] = Color.FromUInt32(0xFFFAFAD2),
            ["LightGray"] = Color.FromUInt32(0xFFD3D3D3), ["LightGreen"] = Color.FromUInt32(0xFF90EE90),
            ["LightPink"] = Color.FromUInt32(0xFFFFB6C1), ["LightSalmon"] = Color.FromUInt32(0xFFFFA07A),
            ["LightSeaGreen"] = Color.FromUInt32(0xFF20B2AA), ["LightSkyBlue"] = Color.FromUInt32(0xFF87CEFA),
            ["LightSlateGray"] = Color.FromUInt32(0xFF778899), ["LightSteelBlue"] = Color.FromUInt32(0xFFB0C4DE),
            ["LightYellow"] = Color.FromUInt32(0xFFFFFFE0), ["Lime"] = Color.FromUInt32(0xFF00FF00),
            ["LimeGreen"] = Color.FromUInt32(0xFF32CD32), ["Linen"] = Color.FromUInt32(0xFFFAF0E6),
            ["Magenta"] = Color.FromUInt32(0xFFFF00FF), ["Maroon"] = Color.FromUInt32(0xFF800000),
            ["MediumAquamarine"] = Color.FromUInt32(0xFF66CDAA), ["MediumBlue"] = Color.FromUInt32(0xFF0000CD),
            ["MediumOrchid"] = Color.FromUInt32(0xFFBA55D3), ["MediumPurple"] = Color.FromUInt32(0xFF9370DB),
            ["MediumSeaGreen"] = Color.FromUInt32(0xFF3CB371), ["MediumSlateBlue"] = Color.FromUInt32(0xFF7B68EE),
            ["MediumSpringGreen"] = Color.FromUInt32(0xFF00FA9A), ["MediumTurquoise"] = Color.FromUInt32(0xFF48D1CC),
            ["MediumVioletRed"] = Color.FromUInt32(0xFFC71585), ["MidnightBlue"] = Color.FromUInt32(0xFF191970),
            ["MintCream"] = Color.FromUInt32(0xFFF5FFFA), ["MistyRose"] = Color.FromUInt32(0xFFFFE4E1),
            ["Moccasin"] = Color.FromUInt32(0xFFFFE4B5), ["NavajoWhite"] = Color.FromUInt32(0xFFFFDEAD),
            ["Navy"] = Color.FromUInt32(0xFF000080), ["OldLace"] = Color.FromUInt32(0xFFFDF5E6),
            ["Olive"] = Color.FromUInt32(0xFF808000), ["OliveDrab"] = Color.FromUInt32(0xFF6B8E23),
            ["Orange"] = Color.FromUInt32(0xFFFFA500), ["OrangeRed"] = Color.FromUInt32(0xFFFF4500),
            ["Orchid"] = Color.FromUInt32(0xFFDA70D6), ["PaleGoldenrod"] = Color.FromUInt32(0xFFEEE8AA),
            ["PaleGreen"] = Color.FromUInt32(0xFF98FB98), ["PaleTurquoise"] = Color.FromUInt32(0xFFAFEEEE),
            ["PaleVioletRed"] = Color.FromUInt32(0xFFDB7093), ["PapayaWhip"] = Color.FromUInt32(0xFFFFEFD5),
            ["PeachPuff"] = Color.FromUInt32(0xFFFFDAB9), ["Peru"] = Color.FromUInt32(0xFFCD853F),
            ["Pink"] = Color.FromUInt32(0xFFFFC0CB), ["Plum"] = Color.FromUInt32(0xFFDDA0DD),
            ["PowderBlue"] = Color.FromUInt32(0xFFB0E0E6), ["Purple"] = Color.FromUInt32(0xFF800080),
            ["Red"] = Color.FromUInt32(0xFFFF0000), ["RosyBrown"] = Color.FromUInt32(0xFFBC8F8F),
            ["RoyalBlue"] = Color.FromUInt32(0xFF4169E1), ["SaddleBrown"] = Color.FromUInt32(0xFF8B4513),
            ["Salmon"] = Color.FromUInt32(0xFFFA8072), ["SandyBrown"] = Color.FromUInt32(0xFFF4A460),
            ["SeaGreen"] = Color.FromUInt32(0xFF2E8B57), ["SeaShell"] = Color.FromUInt32(0xFFFFF5EE),
            ["Sienna"] = Color.FromUInt32(0xFFA0522D), ["Silver"] = Color.FromUInt32(0xFFC0C0C0),
            ["SkyBlue"] = Color.FromUInt32(0xFF87CEEB), ["SlateBlue"] = Color.FromUInt32(0xFF6A5ACD),
            ["SlateGray"] = Color.FromUInt32(0xFF708090), ["Snow"] = Color.FromUInt32(0xFFFFFAFA),
            ["SpringGreen"] = Color.FromUInt32(0xFF00FF7F), ["SteelBlue"] = Color.FromUInt32(0xFF4682B4),
            ["Tan"] = Color.FromUInt32(0xFFD2B48C), ["Teal"] = Color.FromUInt32(0xFF008080),
            ["Thistle"] = Color.FromUInt32(0xFFD8BFD8), ["Tomato"] = Color.FromUInt32(0xFFFF6347),
            ["Turquoise"] = Color.FromUInt32(0xFF40E0D0), ["Violet"] = Color.FromUInt32(0xFFEE82EE),
            ["Wheat"] = Color.FromUInt32(0xFFF5DEB3), ["White"] = Color.FromUInt32(0xFFFFFFFF),
            ["WhiteSmoke"] = Color.FromUInt32(0xFFF5F5F5), ["Yellow"] = Color.FromUInt32(0xFFFFFF00),
            ["YellowGreen"] = Color.FromUInt32(0xFF9ACD32),
        };

        static Colors()
        {
            Transparent = s_named["Transparent"]; AliceBlue = s_named["AliceBlue"]; AntiqueWhite = s_named["AntiqueWhite"];
            Aqua = s_named["Aqua"]; Aquamarine = s_named["Aquamarine"]; Azure = s_named["Azure"]; Beige = s_named["Beige"];
            Bisque = s_named["Bisque"]; Black = s_named["Black"]; BlanchedAlmond = s_named["BlanchedAlmond"]; Blue = s_named["Blue"];
            BlueViolet = s_named["BlueViolet"]; Brown = s_named["Brown"]; BurlyWood = s_named["BurlyWood"]; CadetBlue = s_named["CadetBlue"];
            Chartreuse = s_named["Chartreuse"]; Chocolate = s_named["Chocolate"]; Coral = s_named["Coral"]; CornflowerBlue = s_named["CornflowerBlue"];
            Cornsilk = s_named["Cornsilk"]; Crimson = s_named["Crimson"]; Cyan = s_named["Cyan"]; DarkBlue = s_named["DarkBlue"];
            DarkCyan = s_named["DarkCyan"]; DarkGoldenrod = s_named["DarkGoldenrod"]; DarkGray = s_named["DarkGray"]; DarkGreen = s_named["DarkGreen"];
            DarkKhaki = s_named["DarkKhaki"]; DarkMagenta = s_named["DarkMagenta"]; DarkOliveGreen = s_named["DarkOliveGreen"]; DarkOrange = s_named["DarkOrange"];
            DarkOrchid = s_named["DarkOrchid"]; DarkRed = s_named["DarkRed"]; DarkSalmon = s_named["DarkSalmon"]; DarkSeaGreen = s_named["DarkSeaGreen"];
            DarkSlateBlue = s_named["DarkSlateBlue"]; DarkSlateGray = s_named["DarkSlateGray"]; DarkTurquoise = s_named["DarkTurquoise"]; DarkViolet = s_named["DarkViolet"];
            DeepPink = s_named["DeepPink"]; DeepSkyBlue = s_named["DeepSkyBlue"]; DimGray = s_named["DimGray"]; DodgerBlue = s_named["DodgerBlue"];
            Firebrick = s_named["Firebrick"]; FloralWhite = s_named["FloralWhite"]; ForestGreen = s_named["ForestGreen"]; Fuchsia = s_named["Fuchsia"];
            Gainsboro = s_named["Gainsboro"]; GhostWhite = s_named["GhostWhite"]; Gold = s_named["Gold"]; Goldenrod = s_named["Goldenrod"];
            Gray = s_named["Gray"]; Green = s_named["Green"]; GreenYellow = s_named["GreenYellow"]; Honeydew = s_named["Honeydew"];
            HotPink = s_named["HotPink"]; IndianRed = s_named["IndianRed"]; Indigo = s_named["Indigo"]; Ivory = s_named["Ivory"];
            Khaki = s_named["Khaki"]; Lavender = s_named["Lavender"]; LavenderBlush = s_named["LavenderBlush"]; LawnGreen = s_named["LawnGreen"];
            LemonChiffon = s_named["LemonChiffon"]; LightBlue = s_named["LightBlue"]; LightCoral = s_named["LightCoral"]; LightCyan = s_named["LightCyan"];
            LightGoldenrodYellow = s_named["LightGoldenrodYellow"]; LightGray = s_named["LightGray"]; LightGreen = s_named["LightGreen"]; LightPink = s_named["LightPink"];
            LightSalmon = s_named["LightSalmon"]; LightSeaGreen = s_named["LightSeaGreen"]; LightSkyBlue = s_named["LightSkyBlue"]; LightSlateGray = s_named["LightSlateGray"];
            LightSteelBlue = s_named["LightSteelBlue"]; LightYellow = s_named["LightYellow"]; Lime = s_named["Lime"]; LimeGreen = s_named["LimeGreen"];
            Linen = s_named["Linen"]; Magenta = s_named["Magenta"]; Maroon = s_named["Maroon"]; MediumAquamarine = s_named["MediumAquamarine"];
            MediumBlue = s_named["MediumBlue"]; MediumOrchid = s_named["MediumOrchid"]; MediumPurple = s_named["MediumPurple"]; MediumSeaGreen = s_named["MediumSeaGreen"];
            MediumSlateBlue = s_named["MediumSlateBlue"]; MediumSpringGreen = s_named["MediumSpringGreen"]; MediumTurquoise = s_named["MediumTurquoise"]; MediumVioletRed = s_named["MediumVioletRed"];
            MidnightBlue = s_named["MidnightBlue"]; MintCream = s_named["MintCream"]; MistyRose = s_named["MistyRose"]; Moccasin = s_named["Moccasin"];
            NavajoWhite = s_named["NavajoWhite"]; Navy = s_named["Navy"]; OldLace = s_named["OldLace"]; Olive = s_named["Olive"];
            OliveDrab = s_named["OliveDrab"]; Orange = s_named["Orange"]; OrangeRed = s_named["OrangeRed"]; Orchid = s_named["Orchid"];
            PaleGoldenrod = s_named["PaleGoldenrod"]; PaleGreen = s_named["PaleGreen"]; PaleTurquoise = s_named["PaleTurquoise"]; PaleVioletRed = s_named["PaleVioletRed"];
            PapayaWhip = s_named["PapayaWhip"]; PeachPuff = s_named["PeachPuff"]; Peru = s_named["Peru"]; Pink = s_named["Pink"];
            Plum = s_named["Plum"]; PowderBlue = s_named["PowderBlue"]; Purple = s_named["Purple"]; Red = s_named["Red"];
            RosyBrown = s_named["RosyBrown"]; RoyalBlue = s_named["RoyalBlue"]; SaddleBrown = s_named["SaddleBrown"]; Salmon = s_named["Salmon"];
            SandyBrown = s_named["SandyBrown"]; SeaGreen = s_named["SeaGreen"]; SeaShell = s_named["SeaShell"]; Sienna = s_named["Sienna"];
            Silver = s_named["Silver"]; SkyBlue = s_named["SkyBlue"]; SlateBlue = s_named["SlateBlue"]; SlateGray = s_named["SlateGray"];
            Snow = s_named["Snow"]; SpringGreen = s_named["SpringGreen"]; SteelBlue = s_named["SteelBlue"]; Tan = s_named["Tan"];
            Teal = s_named["Teal"]; Thistle = s_named["Thistle"]; Tomato = s_named["Tomato"]; Turquoise = s_named["Turquoise"];
            Violet = s_named["Violet"]; Wheat = s_named["Wheat"]; White = s_named["White"]; WhiteSmoke = s_named["WhiteSmoke"];
            Yellow = s_named["Yellow"]; YellowGreen = s_named["YellowGreen"];
        }

        private static Dictionary<uint, string>? s_byArgb;

        internal static bool TryGetNamed(string name, out Color color) => s_named.TryGetValue(name, out color);

        internal static bool TryGetName(Color color, out string name)
        {
            if (s_byArgb is null)
            {
                var map = new Dictionary<uint, string>(s_named.Count);
                foreach (var kv in s_named)
                    map.TryAdd(kv.Value.ToUInt32(), kv.Key);
                s_byArgb = map;
            }
            return s_byArgb.TryGetValue(color.ToUInt32(), out name!);
        }
    }

    public partial class SolidColorBrush
    {
        public SolidColorBrush() { }
        public SolidColorBrush(Color color, double opacity = 1.0) { Color = color; Opacity = opacity; }
        public SolidColorBrush(uint color) { Color = Color.FromUInt32(color); Opacity = 1.0; }
        public static SolidColorBrush Parse(string s) => new(Color.Parse(s));
        public IImmutableBrush ToImmutable() => new ImmutableSolidColorBrush(Color, Opacity);
        public override string ToString() => Color.ToString();
    }

    public static partial class Brushes
    {
        private static IImmutableSolidColorBrush B(Color c) => new ImmutableSolidColorBrush(c);
        static Brushes()
        {
            Transparent = B(Colors.Transparent); AliceBlue = B(Colors.AliceBlue); AntiqueWhite = B(Colors.AntiqueWhite);
            Aqua = B(Colors.Aqua); Aquamarine = B(Colors.Aquamarine); Azure = B(Colors.Azure); Beige = B(Colors.Beige);
            Bisque = B(Colors.Bisque); Black = B(Colors.Black); BlanchedAlmond = B(Colors.BlanchedAlmond); Blue = B(Colors.Blue);
            BlueViolet = B(Colors.BlueViolet); Brown = B(Colors.Brown); BurlyWood = B(Colors.BurlyWood); CadetBlue = B(Colors.CadetBlue);
            Chartreuse = B(Colors.Chartreuse); Chocolate = B(Colors.Chocolate); Coral = B(Colors.Coral); CornflowerBlue = B(Colors.CornflowerBlue);
            Cornsilk = B(Colors.Cornsilk); Crimson = B(Colors.Crimson); Cyan = B(Colors.Cyan); DarkBlue = B(Colors.DarkBlue);
            DarkCyan = B(Colors.DarkCyan); DarkGoldenrod = B(Colors.DarkGoldenrod); DarkGray = B(Colors.DarkGray); DarkGreen = B(Colors.DarkGreen);
            DarkKhaki = B(Colors.DarkKhaki); DarkMagenta = B(Colors.DarkMagenta); DarkOliveGreen = B(Colors.DarkOliveGreen); DarkOrange = B(Colors.DarkOrange);
            DarkOrchid = B(Colors.DarkOrchid); DarkRed = B(Colors.DarkRed); DarkSalmon = B(Colors.DarkSalmon); DarkSeaGreen = B(Colors.DarkSeaGreen);
            DarkSlateBlue = B(Colors.DarkSlateBlue); DarkSlateGray = B(Colors.DarkSlateGray); DarkTurquoise = B(Colors.DarkTurquoise); DarkViolet = B(Colors.DarkViolet);
            DeepPink = B(Colors.DeepPink); DeepSkyBlue = B(Colors.DeepSkyBlue); DimGray = B(Colors.DimGray); DodgerBlue = B(Colors.DodgerBlue);
            Firebrick = B(Colors.Firebrick); FloralWhite = B(Colors.FloralWhite); ForestGreen = B(Colors.ForestGreen); Fuchsia = B(Colors.Fuchsia);
            Gainsboro = B(Colors.Gainsboro); GhostWhite = B(Colors.GhostWhite); Gold = B(Colors.Gold); Goldenrod = B(Colors.Goldenrod);
            Gray = B(Colors.Gray); Green = B(Colors.Green); GreenYellow = B(Colors.GreenYellow); Honeydew = B(Colors.Honeydew);
            HotPink = B(Colors.HotPink); IndianRed = B(Colors.IndianRed); Indigo = B(Colors.Indigo); Ivory = B(Colors.Ivory);
            Khaki = B(Colors.Khaki); Lavender = B(Colors.Lavender); LavenderBlush = B(Colors.LavenderBlush); LawnGreen = B(Colors.LawnGreen);
            LemonChiffon = B(Colors.LemonChiffon); LightBlue = B(Colors.LightBlue); LightCoral = B(Colors.LightCoral); LightCyan = B(Colors.LightCyan);
            LightGoldenrodYellow = B(Colors.LightGoldenrodYellow); LightGray = B(Colors.LightGray); LightGreen = B(Colors.LightGreen); LightPink = B(Colors.LightPink);
            LightSalmon = B(Colors.LightSalmon); LightSeaGreen = B(Colors.LightSeaGreen); LightSkyBlue = B(Colors.LightSkyBlue); LightSlateGray = B(Colors.LightSlateGray);
            LightSteelBlue = B(Colors.LightSteelBlue); LightYellow = B(Colors.LightYellow); Lime = B(Colors.Lime); LimeGreen = B(Colors.LimeGreen);
            Linen = B(Colors.Linen); Magenta = B(Colors.Magenta); Maroon = B(Colors.Maroon); MediumAquamarine = B(Colors.MediumAquamarine);
            MediumBlue = B(Colors.MediumBlue); MediumOrchid = B(Colors.MediumOrchid); MediumPurple = B(Colors.MediumPurple); MediumSeaGreen = B(Colors.MediumSeaGreen);
            MediumSlateBlue = B(Colors.MediumSlateBlue); MediumSpringGreen = B(Colors.MediumSpringGreen); MediumTurquoise = B(Colors.MediumTurquoise); MediumVioletRed = B(Colors.MediumVioletRed);
            MidnightBlue = B(Colors.MidnightBlue); MintCream = B(Colors.MintCream); MistyRose = B(Colors.MistyRose); Moccasin = B(Colors.Moccasin);
            NavajoWhite = B(Colors.NavajoWhite); Navy = B(Colors.Navy); OldLace = B(Colors.OldLace); Olive = B(Colors.Olive);
            OliveDrab = B(Colors.OliveDrab); Orange = B(Colors.Orange); OrangeRed = B(Colors.OrangeRed); Orchid = B(Colors.Orchid);
            PaleGoldenrod = B(Colors.PaleGoldenrod); PaleGreen = B(Colors.PaleGreen); PaleTurquoise = B(Colors.PaleTurquoise); PaleVioletRed = B(Colors.PaleVioletRed);
            PapayaWhip = B(Colors.PapayaWhip); PeachPuff = B(Colors.PeachPuff); Peru = B(Colors.Peru); Pink = B(Colors.Pink);
            Plum = B(Colors.Plum); PowderBlue = B(Colors.PowderBlue); Purple = B(Colors.Purple); Red = B(Colors.Red);
            RosyBrown = B(Colors.RosyBrown); RoyalBlue = B(Colors.RoyalBlue); SaddleBrown = B(Colors.SaddleBrown); Salmon = B(Colors.Salmon);
            SandyBrown = B(Colors.SandyBrown); SeaGreen = B(Colors.SeaGreen); SeaShell = B(Colors.SeaShell); Sienna = B(Colors.Sienna);
            Silver = B(Colors.Silver); SkyBlue = B(Colors.SkyBlue); SlateBlue = B(Colors.SlateBlue); SlateGray = B(Colors.SlateGray);
            Snow = B(Colors.Snow); SpringGreen = B(Colors.SpringGreen); SteelBlue = B(Colors.SteelBlue); Tan = B(Colors.Tan);
            Teal = B(Colors.Teal); Thistle = B(Colors.Thistle); Tomato = B(Colors.Tomato); Turquoise = B(Colors.Turquoise);
            Violet = B(Colors.Violet); Wheat = B(Colors.Wheat); White = B(Colors.White); WhiteSmoke = B(Colors.WhiteSmoke);
            Yellow = B(Colors.Yellow); YellowGreen = B(Colors.YellowGreen);
        }
    }

    public abstract partial class Brush
    {
        public static IBrush Parse(string s) => new ImmutableSolidColorBrush(Color.Parse(s));
    }

    public partial class Pen
    {
        public Pen() { }
        public Pen(IBrush? brush, double thickness = 1.0, IDashStyle? dashStyle = null, PenLineCap lineCap = PenLineCap.Flat, PenLineJoin lineJoin = PenLineJoin.Miter, double miterLimit = 10.0)
        {
            Brush = brush;
            Thickness = thickness;
            DashStyle = dashStyle;
            LineCap = lineCap;
            LineJoin = lineJoin;
            MiterLimit = miterLimit;
        }
        public Pen(uint color, double thickness = 1.0, IDashStyle? dashStyle = null, PenLineCap lineCap = PenLineCap.Flat, PenLineJoin lineJoin = PenLineJoin.Miter, double miterLimit = 10.0)
            : this(new ImmutableSolidColorBrush(color), thickness, dashStyle, lineCap, lineJoin, miterLimit) { }
    }

    public partial class FontFamily
    {
        private readonly string _name;

        /// <summary>The families as the native font manager finds them: a family of a registered collection keeps
        /// its collection (<c>fonts:App#Roboto</c>), without which the name would be looked up in the system fonts.</summary>
        internal string NativeName { get; }

        public static FontFamily Default { get; } = new(DefaultFontFamilyName);

        public FontFamily(string name) : this(null, name) { }

        public FontFamily(Uri? baseUri, string name)
        {
            if (string.IsNullOrEmpty(name))
                throw new ArgumentNullException(nameof(name));
            if (baseUri != null && !baseUri.IsAbsoluteUri)
                throw new ArgumentException("Base uri must be an absolute uri.", nameof(baseUri));

            var parts = name.Split(',', StringSplitOptions.TrimEntries);
            var cleanNames = new string[parts.Length];
            var nativeNames = new string[parts.Length];
            Uri? firstSource = null;
            for (int i = 0; i < parts.Length; i++)
            {
                var seg = parts[i];
                int hash = seg.IndexOf('#');
                if (hash != -1 && seg.IndexOf('#', hash + 1) == -1)
                {
                    var pathPart = seg[..hash].Trim();
                    var inner = seg[(hash + 1)..].Trim();
                    cleanNames[i] = inner;
                    nativeNames[i] = pathPart.StartsWith("fonts:", StringComparison.OrdinalIgnoreCase) ? pathPart + "#" + inner : inner;
                    if (i == 0 && pathPart.Length > 0 && Uri.TryCreate(pathPart, UriKind.RelativeOrAbsolute, out var u))
                        firstSource = u;
                }
                else
                {
                    cleanNames[i] = seg;
                    nativeNames[i] = seg;
                }
            }
            NativeName = string.Join(", ", nativeNames);

            FamilyNames = Fonts.FamilyNameCollection.FromNames(cleanNames);
            _name = FamilyNames.PrimaryFamilyName;
            if (parts.Length == 1 && firstSource != null)
            {
                Key = firstSource.IsAbsoluteUri
                    ? new Fonts.FontFamilyKey(firstSource)
                    : new Fonts.FontFamilyKey(firstSource, baseUri);
            }
            else if (parts.Length > 1)
            {
                Key = new Fonts.FontFamilyKey(new Uri(FontManager.CompositeFontScheme + ":" + name, UriKind.Absolute));
            }
        }

        public string Name => _name;
        public Fonts.FamilyNameCollection FamilyNames { get; }
        public Fonts.FontFamilyKey? Key { get; }
        public IReadOnlyList<Typeface> FamilyTypefaces => Array.Empty<Typeface>();
        public static FontFamily Parse(string s) => new(s);
        public static FontFamily Parse(string s, Uri? baseUri) => new(baseUri, s);
        public override string ToString() => Key != null ? $"{Key}#{FamilyNames}" : FamilyNames.ToString();
        public override bool Equals(object? obj) => obj is FontFamily f && FamilyNames == f.FamilyNames && Key == f.Key;
        public override int GetHashCode() => HashCode.Combine(FamilyNames, Key);
        public static bool operator ==(FontFamily? a, FontFamily? b) => ReferenceEquals(a, b) || (a is not null && a.Equals(b));
        public static bool operator !=(FontFamily? a, FontFamily? b) => !(a == b);
        public static implicit operator FontFamily(string s) => new(s);
    }

    public abstract partial class Geometry
    {
        internal string? PathData { get; set; }
        public event EventHandler? Changed;
        internal virtual Rect GetLocalBounds() => default;
        public Rect Bounds
        {
            get
            {
                var r = GetLocalBounds();
                return Transform != null ? r.TransformToAABB(Transform.Value) : r;
            }
        }
        protected void InvalidateGeometry() => Changed?.Invoke(this, EventArgs.Empty);
        internal void InvalidateGeometryInternal() => InvalidateGeometry();
        protected static void AffectsGeometry(params AvaloniaProperty[] properties)
        {
            foreach (var p in properties)
                p.Changed.AddClassHandler<Geometry>((g, _) => g.InvalidateGeometry());
        }
        public static Geometry Parse(string s) => StreamGeometry.Parse(s);
    }
}

namespace Avalonia.Media.Immutable
{
    public partial class ImmutableSolidColorBrush
    {
        private readonly Color _color;
        private readonly double _opacity;

        public ImmutableSolidColorBrush(Color color, double opacity = 1.0, ImmutableTransform? transform = null)
        {
            _color = color;
            _opacity = opacity;
        }
        public ImmutableSolidColorBrush(uint color) : this(Color.FromUInt32(color)) { }
        public ImmutableSolidColorBrush(ISolidColorBrush source) : this(source.Color, source.Opacity) { }

        public Color Color => _color;
        public double Opacity => _opacity;
        public override string ToString() => _color.ToString();
        public override bool Equals(object? obj) => obj is ImmutableSolidColorBrush b && _color == b._color && _opacity.Equals(b._opacity);
        public override int GetHashCode() => HashCode.Combine(_color, _opacity);
    }
}

namespace Avalonia
{
    internal static class FerroTypeConverter
    {
        public static object? Convert(object? value, Type targetType)
        {
            if (value is null) return targetType.IsValueType ? Activator.CreateInstance(targetType) : null;
            if (targetType.IsInstanceOfType(value)) return value;
            var underlying = Nullable.GetUnderlyingType(targetType) ?? targetType;
            if (underlying.IsInstanceOfType(value)) return value;

            if (value is string s)
            {
                if (underlying == typeof(string)) return s;
                if (underlying == typeof(bool)) return bool.Parse(s);
                if (underlying == typeof(int)) return int.Parse(s, CultureInfo.InvariantCulture);
                if (underlying == typeof(long)) return long.Parse(s, CultureInfo.InvariantCulture);
                if (underlying == typeof(double)) return s.Equals("Auto", StringComparison.OrdinalIgnoreCase) ? double.NaN : double.Parse(s, CultureInfo.InvariantCulture);
                if (underlying == typeof(float)) return float.Parse(s, CultureInfo.InvariantCulture);
                if (underlying == typeof(decimal)) return decimal.Parse(s, CultureInfo.InvariantCulture);
                if (underlying == typeof(Point)) return Point.Parse(s);
                if (underlying == typeof(Vector)) return Vector.Parse(s);
                if (underlying == typeof(Size)) return Size.Parse(s);
                if (underlying == typeof(Rect)) return Rect.Parse(s);
                if (underlying == typeof(Thickness)) return Thickness.Parse(s);
                if (underlying == typeof(CornerRadius)) return CornerRadius.Parse(s);
                if (underlying == typeof(Color)) return Color.Parse(s);
                if (underlying == typeof(IBrush) || underlying == typeof(IImmutableBrush) || underlying == typeof(IImmutableSolidColorBrush) || underlying == typeof(ISolidColorBrush))
                    return new ImmutableSolidColorBrush(Color.Parse(s));
                if (underlying == typeof(SolidColorBrush)) return SolidColorBrush.Parse(s);
                if (underlying == typeof(FontFamily)) return FontFamily.Parse(s);
                if (underlying == typeof(Geometry)) return Geometry.Parse(s);
                if (underlying == typeof(Uri)) return new Uri(s, UriKind.RelativeOrAbsolute);
                if (underlying == typeof(TimeSpan)) return TimeSpan.Parse(s, CultureInfo.InvariantCulture);
                if (underlying == typeof(CultureInfo)) return CultureInfo.GetCultureInfo(s);
                if (underlying == typeof(Styling.ThemeVariant))
                {
                    if (s.Equals("Light", StringComparison.OrdinalIgnoreCase)) return Styling.ThemeVariant.Light;
                    if (s.Equals("Dark", StringComparison.OrdinalIgnoreCase)) return Styling.ThemeVariant.Dark;
                    if (s.Equals("Default", StringComparison.OrdinalIgnoreCase)) return Styling.ThemeVariant.Default;
                    return new Styling.ThemeVariant(s, null);
                }
                if (underlying == typeof(Animation.Cue)) return Animation.Cue.Parse(s, CultureInfo.InvariantCulture);
                if (underlying.IsEnum) return Enum.Parse(underlying, s, ignoreCase: true);
                if (underlying.IsValueType && !underlying.IsPrimitive)
                {
                    var staticProp = underlying.GetProperty(s, System.Reflection.BindingFlags.Public | System.Reflection.BindingFlags.Static | System.Reflection.BindingFlags.IgnoreCase);
                    if (staticProp != null && staticProp.PropertyType == underlying)
                        return staticProp.GetValue(null);
                }
                if (underlying == typeof(Collections.AvaloniaList<double>) || underlying == typeof(IList<double>) || underlying == typeof(IReadOnlyList<double>))
                {
                    var list = new Collections.AvaloniaList<double>();
                    foreach (var tok in s.Split(new[] { ',', ' ', '\t', '\r', '\n' }, StringSplitOptions.RemoveEmptyEntries))
                        list.Add(double.Parse(tok, CultureInfo.InvariantCulture));
                    return list;
                }
                if (underlying.IsGenericType)
                {
                    var genDef = underlying.GetGenericTypeDefinition();
                    if (genDef == typeof(IReadOnlyList<>) || genDef == typeof(IList<>) || genDef == typeof(IEnumerable<>) || genDef == typeof(List<>) || genDef == typeof(Collections.AvaloniaList<>))
                    {
                        var elemT = underlying.GetGenericArguments()[0];
                        var listType = genDef == typeof(Collections.AvaloniaList<>)
                            ? typeof(Collections.AvaloniaList<>).MakeGenericType(elemT)
                            : typeof(List<>).MakeGenericType(elemT);
                        var list = (System.Collections.IList)Activator.CreateInstance(listType)!;
                        var seps = s.Contains(',') ? new[] { ',' } : new[] { ' ', '\t', '\r', '\n' };
                        foreach (var tok in s.Split(seps, StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries))
                            list.Add(Convert(tok, elemT));
                        return list;
                    }
                }
                var tc = System.ComponentModel.TypeDescriptor.GetConverter(underlying);
                if (tc != null && tc.CanConvertFrom(typeof(string)))
                    return tc.ConvertFrom(null, CultureInfo.InvariantCulture, s);
                var parseMethod = underlying.GetMethod("Parse", new[] { typeof(string) });
                if (parseMethod != null && parseMethod.IsStatic)
                    return parseMethod.Invoke(null, new object[] { s });
            }

            if (underlying == typeof(string)) return value.ToString();
            if (underlying.IsEnum)
            {
                if (value is IConvertible) return Enum.ToObject(underlying, System.Convert.ToInt64(value, CultureInfo.InvariantCulture));
            }
            if (underlying == typeof(IBrush) && value is Color c) return new ImmutableSolidColorBrush(c);
            var conv = System.ComponentModel.TypeDescriptor.GetConverter(underlying);
            if (conv != null && conv.CanConvertFrom(value.GetType()))
                return conv.ConvertFrom(null, CultureInfo.InvariantCulture, value);
            if (value is IConvertible && typeof(IConvertible).IsAssignableFrom(underlying))
                return System.Convert.ChangeType(value, underlying, CultureInfo.InvariantCulture);

            return value;
        }
    }
}
