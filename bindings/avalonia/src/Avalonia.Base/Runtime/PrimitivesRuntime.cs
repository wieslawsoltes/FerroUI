#nullable enable
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Runtime.CompilerServices;
using Avalonia.Media;
using Avalonia.Media.Immutable;

namespace Avalonia
{
    public sealed partial class UnsetValueType { internal static readonly UnsetValueType Instance = new(); }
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
                var (source, names) = (Key is { } key ? Uri.UnescapeDataString(key.Source.OriginalString) : null, FamilyNames.ToString());
                if (source != null)
                    names = !source.StartsWith(FontManager.CompositeFontScheme, StringComparison.Ordinal) ? Fonts.AssetFonts.CollectionOf(source, Key!.BaseUri, ref isFinal) is { } collection ? collection + "#" + names : names
                        : string.Join(", ", source[(FontManager.CompositeFontScheme.Length + 1)..].Split(',', StringSplitOptions.TrimEntries).Select(name =>
                        {
                            int at = name.IndexOf('#');
                            return at > 0 && Fonts.AssetFonts.CollectionOf(name[..at], Key!.BaseUri, ref isFinal) is { } part ? part + name[at..] : name[(at + 1)..];
                        }));
                if (isFinal) _nativeName = names;
                return names;
            }
        }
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
        public ImmutableSolidColorBrush(ISolidColorBrush source) : this(source.Color, source.Opacity) { }

        public Color Color => _color;
        public double Opacity => _opacity;
        public override string ToString() => _color.ToString();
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
