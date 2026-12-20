#nullable enable
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Globalization;
using System.Linq;
using Avalonia.Animation;
using Avalonia.Animation.Easings;
using Avalonia.Collections;
using Avalonia.Media;
using Avalonia.Media.Transformation;
using Avalonia.Styling;
using Avalonia.Utilities;
using FerroUI.Avalonia.Interop;

// What markup writes as text: the parsers of the types and the converters the compiler of markup asks.

namespace Avalonia.Utilities
{
    /// <summary>A converter from the text of markup.</summary>
    internal static class TextConverter
    {
        internal static bool IsText(Type type) => type == typeof(string);
        internal static object? From(object? value, Func<string, object?> parse) => value is string text ? parse(text) : null;

        /// <summary>The numbers of a text between commas or spaces.</summary>
        internal static double[] Numbers(string text, int count, string what)
        {
            var parts = text.Split([',', ' '], StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
            if (parts.Length != count) throw new FormatException($"Invalid {what}: '{text}'.");
            return Array.ConvertAll(parts, static part => double.Parse(part, CultureInfo.InvariantCulture));
        }
    }
}

namespace Avalonia.Animation
{
    public partial class IterationCountTypeConverter
    {
        public override bool CanConvertFrom(ITypeDescriptorContext? context, Type sourceType) => TextConverter.IsText(sourceType);
        public override object? ConvertFrom(ITypeDescriptorContext? context, CultureInfo? culture, object value) => TextConverter.From(value, static text => IterationCount.Parse(text));
    }

    public partial class KeySplineTypeConverter
    {
        public override bool CanConvertFrom(ITypeDescriptorContext? context, Type sourceType) => TextConverter.IsText(sourceType);
        public override object? ConvertFrom(ITypeDescriptorContext? context, CultureInfo? culture, object value) => TextConverter.From(value, static text => KeySpline.Parse(text, CultureInfo.InvariantCulture));
    }

    public sealed partial class KeySpline
    {
        public KeySpline(double x1, double y1, double x2, double y2) => (ControlPointX1, ControlPointY1, ControlPointX2, ControlPointY2) = (x1, y1, x2, y2);

        public double GetSplineProgress(double linearProgress) => Easing.Native(FormattableString.Invariant($"{ControlPointX1},{ControlPointY1},{ControlPointX2},{ControlPointY2}"), linearProgress);
        public bool IsValid() => ControlPointX1 is >= 0 and <= 1 && ControlPointX2 is >= 0 and <= 1;

        public static KeySpline Parse(string value, CultureInfo? culture)
        {
            var points = TextConverter.Numbers(value, 4, nameof(KeySpline));
            return new KeySpline(points[0], points[1], points[2], points[3]);
        }
    }
}

namespace Avalonia.Animation.Easings
{
    public partial class EasingTypeConverter
    {
        public override bool CanConvertFrom(ITypeDescriptorContext? context, Type sourceType) => TextConverter.IsText(sourceType);
        public override object? ConvertFrom(ITypeDescriptorContext? context, CultureInfo? culture, object value) => TextConverter.From(value, Easing.Parse);
    }

    public abstract partial class Easing
    {
        public static Easing Parse(string e)
        {
            if (e.Contains(',')) return new SplineEasing(KeySpline.Parse(e, CultureInfo.InvariantCulture));
            var type = typeof(Easing).Assembly.GetType($"{typeof(Easing).Namespace}.{e.Trim()}");
            return type is { IsAbstract: false } && type.IsSubclassOf(typeof(Easing)) ? (Easing)Activator.CreateInstance(type)!
                : throw new FormatException($"Easing \"{e}\" was not found in {typeof(Easing).Namespace} namespace.");
        }

        /// <summary>The curve of FerroUI of the same name.</summary>
        internal virtual string FerroName => GetType().Name;

        internal static unsafe double Native(string name, double progress)
        {
            Span<byte> bytes = stackalloc byte[128];
            if (!System.Text.Encoding.UTF8.TryGetBytes(name, bytes, out int length)) return progress;
            fixed (byte* first = bytes) return FerroImports.Ease(first, length, progress);
        }
    }
}

namespace Avalonia.Animation.Easings
{
    public partial class SpringEasing
    {
        internal override string FerroName => FormattableString.Invariant($"spring:{Mass},{Stiffness},{Damping},{InitialVelocity}");
        public override double Ease(double progress) => Native(FerroName, progress);
    }

    public partial class SplineEasing
    {
        internal override string FerroName => FormattableString.Invariant($"{X1},{Y1},{X2},{Y2}");
        public override double Ease(double progress) => Native(FerroName, progress);
        public SplineEasing(KeySpline keySpline) => (X1, Y1, X2, Y2) = (keySpline.ControlPointX1, keySpline.ControlPointY1, keySpline.ControlPointX2, keySpline.ControlPointY2);
    }
}

namespace Avalonia.Collections
{
    public partial class AvaloniaListConverter<T>
    {
        public override bool CanConvertFrom(ITypeDescriptorContext? context, Type sourceType) => TextConverter.IsText(sourceType);

        public override object? ConvertFrom(ITypeDescriptorContext? context, CultureInfo? culture, object value)
            => TextConverter.From(value, static text => new AvaloniaList<T>(text.Split(',').Select(static part
                => FerroTypeConverter.Convert(part.Trim(), typeof(T)) is T item ? item : throw new InvalidCastException($"Could not convert '{part}' to {typeof(T)}."))));
    }
}

namespace Avalonia.Data
{
    public partial class CultureInfoIetfLanguageTagConverter
    {
        public override bool CanConvertFrom(ITypeDescriptorContext? context, Type sourceType) => TextConverter.IsText(sourceType);
        public override object? ConvertFrom(ITypeDescriptorContext? context, CultureInfo? culture, object value) => TextConverter.From(value, CultureInfo.GetCultureInfoByIetfLanguageTag);
    }
}

namespace Avalonia.Media
{
    public partial class BrushConverter
    {
        public override bool CanConvertFrom(ITypeDescriptorContext? context, Type sourceType) => TextConverter.IsText(sourceType);
        public override object? ConvertFrom(ITypeDescriptorContext? context, CultureInfo? culture, object value) => TextConverter.From(value, Brush.Parse);
    }

    public partial class EffectConverter
    {
        public override bool CanConvertFrom(ITypeDescriptorContext? context, Type sourceType) => TextConverter.IsText(sourceType);
        public override object? ConvertFrom(ITypeDescriptorContext? context, CultureInfo? culture, object value) => TextConverter.From(value, Effect.Parse);
    }

    public partial class TransformConverter
    {
        public override bool CanConvertFrom(ITypeDescriptorContext? context, Type sourceType) => TextConverter.IsText(sourceType);
        public override object? ConvertFrom(ITypeDescriptorContext? context, CultureInfo? culture, object value) => TextConverter.From(value, TransformOperations.Parse);
    }

    public abstract partial class Transform
    {
        public static Transform Parse(string s) => new MatrixTransform(Matrix.Parse(s));
    }

    public partial class Effect
    {
        /// <summary>`blur(radius)` or `drop-shadow(x y [radius] [color])`.</summary>
        public static IEffect Parse(string s)
        {
            var text = s.Trim();
            if (!text.EndsWith(')')) throw new ArgumentException($"Unable to parse effect: {s}");
            if (text.StartsWith("blur(", StringComparison.Ordinal)) return new ImmutableBlurEffect(double.Parse(text[5..^1], CultureInfo.InvariantCulture));
            if (!text.StartsWith("drop-shadow(", StringComparison.Ordinal)) throw new ArgumentException($"Unable to parse effect: {s}");
            var parts = text[12..^1].Split([' ', ','], 4, StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
            if (parts.Length < 2) throw new ArgumentException($"Unable to parse effect: {s}");
            double Number(int at) => double.Parse(parts[at], CultureInfo.InvariantCulture);
            return new ImmutableDropShadowEffect(Number(0), Number(1), parts.Length > 2 ? Number(2) : 0, parts.Length > 3 ? Color.Parse(parts[3]) : Colors.Black, 1);
        }
    }
}

namespace Avalonia.Styling
{
    public partial class ThemeVariantTypeConverter
    {
        public override bool CanConvertFrom(ITypeDescriptorContext? context, Type sourceType) => TextConverter.IsText(sourceType);
        public override object? ConvertFrom(ITypeDescriptorContext? context, CultureInfo? culture, object value) => value switch
        {
            nameof(ThemeVariant.Default) => ThemeVariant.Default,
            nameof(ThemeVariant.Light) => ThemeVariant.Light,
            nameof(ThemeVariant.Dark) => ThemeVariant.Dark,
            _ => throw new NotSupportedException("ThemeVariant type converter supports only build in variants. For custom variants please use x:Static markup extension."),
        };
    }
}

namespace Avalonia
{
    public readonly partial struct PixelSize { public static PixelSize Parse(string s) => TextConverter.Numbers(s, 2, nameof(PixelSize)) is var n ? new((int)n[0], (int)n[1]) : default; }
    public readonly partial struct Vector3D { public static Vector3D Parse(string s) => TextConverter.Numbers(s, 3, nameof(Vector3D)) is var n ? new(n[0], n[1], n[2]) : default; }
}

namespace Avalonia.Input
{
    public partial class Cursor
    {
        private readonly StandardCursorType _type;
        /// <summary>The picture of a cursor of its own, and the point of it that points.</summary>
        internal Media.Imaging.Bitmap? Picture { get; }
        internal PixelPoint HotSpot { get; }

        public static readonly Cursor Default = new(StandardCursorType.Arrow);

        public Cursor(StandardCursorType cursorType) => _type = cursorType;
        public Cursor(Media.Imaging.Bitmap cursor, PixelPoint hotSpot) => (Picture, HotSpot) = (cursor, hotSpot);

        public void Dispose() { }
        public static Cursor Parse(string s) => Enum.TryParse<StandardCursorType>(s, true, out var type) ? new Cursor(type) : throw new ArgumentException($"Unrecognized cursor type '{s}'.");
        public override string ToString() => Picture != null ? "BitmapCursor" : _type.ToString();
    }
}
