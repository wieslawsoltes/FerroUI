#nullable enable
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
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

}

namespace Avalonia.Media
{

    public sealed partial class Colors
    {
        private static Dictionary<uint, string>? s_byArgb;

        internal static bool TryGetNamed(string name, out Color color) => Named.TryGetValue(name, out color);

        internal static bool TryGetName(Color color, out string name)
        {
            if (s_byArgb is null)
            {
                var map = new Dictionary<uint, string>(Named.Count);
                foreach (var kv in Named)
                    map.TryAdd(kv.Value.ToUInt32(), kv.Key);
                s_byArgb = map;
            }
            return s_byArgb.TryGetValue(color.ToUInt32(), out name!);
        }
    }

    public partial class FontFamily
    {
        private readonly string _name;
        private readonly (string? Path, string Name)[] _parts;
        private readonly Uri? _baseUri;
        private string? _nativeName;

        /// <summary>The families as the native font manager finds them: a family of a registered collection keeps
        /// its collection (<c>fonts:App#Roboto</c>), and one of the assets of an application gets one, without which the
        /// name would be looked up in the system fonts.</summary>
        internal string NativeName
        {
            get
            {
                if (_nativeName != null) return _nativeName;
                bool isFinal = true;
                var name = string.Join(", ", _parts.Select(part => Fonts.AssetFonts.CollectionOf(part.Path, _baseUri, ref isFinal) is { } collection ? collection + "#" + part.Name : part.Name));
                if (isFinal) _nativeName = name;
                return name;
            }
        }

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
            (_parts, _baseUri) = (new (string?, string)[parts.Length], baseUri);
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
                    _parts[i] = (pathPart.Length == 0 ? null : pathPart, inner);
                    if (i == 0 && pathPart.Length > 0 && Uri.TryCreate(pathPart, UriKind.RelativeOrAbsolute, out var u))
                        firstSource = u;
                }
                else
                {
                    cleanNames[i] = seg;
                    _parts[i] = (null, seg);
                }
            }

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
