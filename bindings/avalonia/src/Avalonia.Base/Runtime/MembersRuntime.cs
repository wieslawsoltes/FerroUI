#nullable enable
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Numerics;
using System.Threading.Tasks;
using Avalonia.Controls;
using Avalonia.Data;
using Avalonia.Input;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using Avalonia.Reactive;
using Avalonia.VisualTree;
using FerroUI.Avalonia.Interop;

namespace Avalonia
{
    public static partial class AvaloniaObjectExtensions
    {
        public static object? GetBaseValue(this AvaloniaObject target, AvaloniaProperty property) => target.GetBaseValueBoxed(property);

        public static Optional<T> GetBaseValue<T>(this AvaloniaObject target, AvaloniaProperty<T> property)
            => target.GetBaseValueBoxed(property) is T value ? new Optional<T>(value) : Optional<T>.Empty;

        public static IObservable<BindingValue<object>> GetBindingObservable(this AvaloniaObject o, AvaloniaProperty property)
            => new MappedObservable<object?, BindingValue<object>>(o.GetObservable(property), static value => new BindingValue<object>(value!));

        public static IObservable<BindingValue<T>> GetBindingObservable<T>(this AvaloniaObject o, AvaloniaProperty<T> property)
            => new MappedObservable<T, BindingValue<T>>(o.GetObservable(property), static value => new BindingValue<T>(value));

        public static IObservable<BindingValue<TResult>> GetBindingObservable<TResult>(this AvaloniaObject o, AvaloniaProperty property, Func<object?, TResult> converter)
            => new MappedObservable<object?, BindingValue<TResult>>(o.GetObservable(property), value => new BindingValue<TResult>(converter(value)));

        public static IObservable<BindingValue<TResult>> GetBindingObservable<TSource, TResult>(this AvaloniaObject o, AvaloniaProperty<TSource> property, Func<TSource, TResult> converter)
            => new MappedObservable<TSource, BindingValue<TResult>>(o.GetObservable(property), value => new BindingValue<TResult>(converter(value)));

        public static IObservable<TResult> GetObservable<TSource, TResult>(this AvaloniaObject o, AvaloniaProperty<TSource> property, Func<TSource, TResult> converter)
            => new MappedObservable<TSource, TResult>(o.GetObservable(property), converter);

        public static IObservable<TResult> GetObservable<TResult>(this AvaloniaObject o, AvaloniaProperty property, Func<object?, TResult> converter)
            => new MappedObservable<object?, TResult>(o.GetObservable(property), converter);
    }

    internal sealed class MappedObservable<TSource, TResult>(IObservable<TSource> source, Func<TSource, TResult> map) : IObservable<TResult>
    {
        public IDisposable Subscribe(IObserver<TResult> observer)
            => source.Subscribe(new AnonymousObserver<TSource>(value => observer.OnNext(map(value)), observer.OnError, observer.OnCompleted));
    }

    public static partial class StyledElementExtensions
    {
        private static readonly Dictionary<string, AvaloniaProperty> s_classes = new();

        public static IDisposable BindClass(this StyledElement target, string className, BindingBase source, object? anchor)
            => target.Bind(GetClassProperty(className), source);

        public static AvaloniaProperty GetClassProperty(string className)
        {
            string name = className.StartsWith("Classes.", StringComparison.Ordinal) ? className["Classes.".Length..] : className;
            lock (s_classes)
            {
                if (s_classes.TryGetValue(name, out var known)) return known;
                var made = AvaloniaProperty.Register<StyledElement, bool>("__AvaloniaReserved::Classes::" + name);
                made.Changed.Subscribe(new AnonymousObserver<AvaloniaPropertyChangedEventArgs<bool>>(e =>
                {
                    if (e.Sender is StyledElement element) element.Classes.Set(name, e.NewValue.GetValueOrDefault());
                }));
                return s_classes[name] = made;
            }
        }
    }

    public partial struct Vector3D
    {
        public double Length => Math.Sqrt(Dot(this, this));
        public Vector3D Abs() => new(Math.Abs(X), Math.Abs(Y), Math.Abs(Z));
        public static double Dot(Vector3D vector1, Vector3D vector2) => vector1.X * vector2.X + vector1.Y * vector2.Y + vector1.Z * vector2.Z;
        public static Vector3D Add(Vector3D left, Vector3D right) => left + right;
        public static Vector3D Substract(Vector3D left, Vector3D right) => left - right;
        public static Vector3D Multiply(Vector3D left, Vector3D right) => new(left.X * right.X, left.Y * right.Y, left.Z * right.Z);
        public static Vector3D Multiply(Vector3D left, double right) => left * right;
        public static Vector3D Divide(Vector3D left, Vector3D right) => new(left.X / right.X, left.Y / right.Y, left.Z / right.Z);
        public static Vector3D Divide(Vector3D left, double right) => new(left.X / right, left.Y / right, left.Z / right);
        public static Vector3D Max(Vector3D left, Vector3D right) => new(Math.Max(left.X, right.X), Math.Max(left.Y, right.Y), Math.Max(left.Z, right.Z));
        public static Vector3D Min(Vector3D left, Vector3D right) => new(Math.Min(left.X, right.X), Math.Min(left.Y, right.Y), Math.Min(left.Z, right.Z));
        public static Vector3D Clamp(Vector3D value, Vector3D min, Vector3D max) => Min(Max(value, min), max);
        public static Vector3D Normalize(Vector3D value) => Divide(value, value.Length);
        public static double DistanceSquared(Vector3D value1, Vector3D value2) => Dot(value1 - value2, value1 - value2);
        public static double Distance(Vector3D value1, Vector3D value2) => Math.Sqrt(DistanceSquared(value1, value2));
        public static implicit operator Vector3D(Vector3 vector) => new(vector.X, vector.Y, vector.Z);
        public static Vector3D operator +(Vector3D left, Vector3D right) => new(left.X + right.X, left.Y + right.Y, left.Z + right.Z);
        public static Vector3D operator -(Vector3D left, Vector3D right) => new(left.X - right.X, left.Y - right.Y, left.Z - right.Z);
        public static Vector3D operator -(Vector3D v) => new(-v.X, -v.Y, -v.Z);
        public static Vector3D operator *(Vector3D left, double right) => new(left.X * right, left.Y * right, left.Z * right);
    }
}

namespace Avalonia.Reactive
{
    public partial class AnonymousObserver<T>
    {
        private readonly Action<T> _onNext;
        private readonly Action<Exception> _onError;
        private readonly Action _onCompleted;

        protected internal AnonymousObserver() : this(static _ => { }) { }
        public AnonymousObserver(Action<T> onNext) : this(onNext, static error => throw error, static () => { }) { }
        public AnonymousObserver(Action<T> onNext, Action<Exception> onError) : this(onNext, onError, static () => { }) { }
        public AnonymousObserver(Action<T> onNext, Action onCompleted) : this(onNext, static error => throw error, onCompleted) { }

        public AnonymousObserver(Action<T> onNext, Action<Exception> onError, Action onCompleted)
            => (_onNext, _onError, _onCompleted) = (onNext ?? throw new ArgumentNullException(nameof(onNext)), onError ?? throw new ArgumentNullException(nameof(onError)), onCompleted ?? throw new ArgumentNullException(nameof(onCompleted)));

        public AnonymousObserver(TaskCompletionSource<T> tcs)
        {
            ArgumentNullException.ThrowIfNull(tcs);
            (_onNext, _onError, _onCompleted) = (tcs.SetResult, tcs.SetException, static () => { });
        }

        public void OnNext(T value) => _onNext(value);
        public void OnError(Exception error) => _onError(error);
        public void OnCompleted() => _onCompleted();
    }
}

namespace Avalonia.Media
{
    public partial class FontFeature
    {
        /// <summary>Reads a feature as `liga`, `+liga`, `-liga`, `ss01=2` or `kern[2:5]=0`.</summary>
        public static FontFeature Parse(string s)
        {
            var match = System.Text.RegularExpressions.Regex.Match(s ?? throw new ArgumentNullException(nameof(s)), """^\s*(?<on>[+-])?\s*(?<tag>\w{4})\s*(\[\s*(?<start>\d+)?(\s*(?<to>:)\s*)?(?<end>\d+)?\s*\])?\s*(?(on)()|(=\s*(?<value>\d+|on|off))?)\s*$""", System.Text.RegularExpressions.RegexOptions.ExplicitCapture);
            if (!match.Success || match.Groups["start"].Success && !match.Groups["to"].Success && match.Groups["end"].Success) throw new FormatException("The text is no font feature.");
            int Number(string name, int missing) => match.Groups[name].Success ? int.Parse(match.Groups[name].Value, CultureInfo.InvariantCulture) : missing;
            int start = Number("start", 0);
            return new FontFeature
            {
                Tag = match.Groups["tag"].Value, Start = start,
                End = match.Groups["start"].Success && !match.Groups["to"].Success ? start + 1 : Number("end", -1),
                Value = match.Groups["on"].Value == "-" || match.Groups["value"].Value == "off" ? 0 : match.Groups["value"].Value == "on" ? 1 : Number("value", 1),
            };
        }
    }

    public partial class FontFeatureCollection
    {
        public FontFeatureCollection(IEnumerable<FontFeature> fontFeatures) : base(fontFeatures) { }

        public static FontFeatureCollection Parse(string s)
            => new(s.Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries).Select(FontFeature.Parse));
    }

    public sealed partial class FontManager
    {
        private SystemFontList? _systemFonts;

        public Fonts.IFontCollection SystemFonts => _systemFonts ??= new SystemFontList();

        /// <summary>The fonts of the system, as FerroUI finds them.</summary>
        private sealed class SystemFontList : Fonts.FontCollectionBase
        {
            internal unsafe SystemFontList()
            {
                var names = NativeBytes.Of((write, state) => FerroImports.SystemFonts(write, state));
                foreach (var name in System.Text.Encoding.UTF8.GetString(names.ToArray()).Split('\n', StringSplitOptions.RemoveEmptyEntries)) AddFontFamily(new FontFamily(name));
            }

            public override Uri Key { get; } = new(SystemFontScheme + ":SystemFonts", UriKind.Absolute);
        }
    }

    public static partial class BrushExtensions
    {
        public static IImmutableBrush ToImmutable(this IBrush brush) => brush switch
        {
            null => throw new ArgumentNullException(nameof(brush)),
            IImmutableBrush immutable => immutable,
            ISolidColorBrush solid => new Immutable.ImmutableSolidColorBrush(solid),
            ILinearGradientBrush linear => new Immutable.ImmutableLinearGradientBrush(StopsOf(linear), linear.Opacity, TransformOf(linear), linear.TransformOrigin, linear.SpreadMethod, linear.StartPoint, linear.EndPoint),
            IRadialGradientBrush radial => new Immutable.ImmutableRadialGradientBrush(StopsOf(radial), radial.Opacity, TransformOf(radial), radial.TransformOrigin, radial.SpreadMethod, radial.Center, radial.GradientOrigin, radial.RadiusX, radial.RadiusY),
            IConicGradientBrush conic => new Immutable.ImmutableConicGradientBrush(StopsOf(conic), conic.Opacity, TransformOf(conic), conic.TransformOrigin, conic.SpreadMethod, conic.Center, conic.Angle),
            _ => throw new ArgumentException($"A {brush.GetType().Name} has no immutable form.", nameof(brush)),
        };

        private static Immutable.ImmutableTransform? TransformOf(IBrush brush) => brush.Transform is null ? null : new(brush.Transform.Value);
        private static List<Immutable.ImmutableGradientStop> StopsOf(IGradientBrush brush) => brush.GradientStops.Select(stop => new Immutable.ImmutableGradientStop(stop.Offset, stop.Color)).ToList();

        public static Immutable.ImmutableDashStyle ToImmutable(this IDashStyle style)
            => style as Immutable.ImmutableDashStyle ?? new Immutable.ImmutableDashStyle(style.Dashes!, style.Offset);

        public static Immutable.ImmutablePen ToImmutable(this IPen pen)
            => pen as Immutable.ImmutablePen ?? new Immutable.ImmutablePen(pen.Brush?.ToImmutable(), pen.Thickness, pen.DashStyle?.ToImmutable(), pen.LineCap, pen.LineJoin, pen.MiterLimit);
    }

    public readonly partial struct RenderOptions
    {
        internal static RenderOptions Of(Visual visual) => visual.Options?.Render ?? default;

        private static void Set(Visual visual, RenderOptions options)
        {
            (visual.Options ??= new VisualOptions()).Render = options;
            FerroImports.VisualRenderOptions(visual.FerroHandle, (int)options.TextRenderingMode, (int)options.BitmapInterpolationMode, (int)options.EdgeMode, (int)options.BitmapBlendingMode,
                options.RequiresFullOpacityHandling is { } full ? full ? 1 : 0 : -1);
        }

        public static BitmapBlendingMode GetBitmapBlendingMode(Visual visual) => Of(visual).BitmapBlendingMode;
        public static void SetBitmapBlendingMode(Visual visual, BitmapBlendingMode value) => Set(visual, Of(visual) with { BitmapBlendingMode = value });
        public static BitmapInterpolationMode GetBitmapInterpolationMode(Visual visual) => Of(visual).BitmapInterpolationMode;
        public static void SetBitmapInterpolationMode(Visual visual, BitmapInterpolationMode value) => Set(visual, Of(visual) with { BitmapInterpolationMode = value });
        public static EdgeMode GetEdgeMode(Visual visual) => Of(visual).EdgeMode;
        public static void SetEdgeMode(Visual visual, EdgeMode value) => Set(visual, Of(visual) with { EdgeMode = value });
        public static bool? GetRequiresFullOpacityHandling(Visual visual) => Of(visual).RequiresFullOpacityHandling;
        public static void SetRequiresFullOpacityHandling(Visual visual, bool? value) => Set(visual, Of(visual) with { RequiresFullOpacityHandling = value });
        public static TextRenderingMode GetTextRenderingMode(Visual visual) => TextOptions.GetTextRenderingMode(visual);
        public static void SetTextRenderingMode(Visual visual, TextRenderingMode value) => TextOptions.SetTextRenderingMode(visual, value);

        public RenderOptions MergeWith(RenderOptions other) => new()
        {
            BitmapInterpolationMode = BitmapInterpolationMode == BitmapInterpolationMode.Unspecified ? other.BitmapInterpolationMode : BitmapInterpolationMode,
            EdgeMode = EdgeMode == EdgeMode.Unspecified ? other.EdgeMode : EdgeMode,
            TextRenderingMode = TextRenderingMode == TextRenderingMode.Unspecified ? other.TextRenderingMode : TextRenderingMode,
            BitmapBlendingMode = BitmapBlendingMode == BitmapBlendingMode.Unspecified ? other.BitmapBlendingMode : BitmapBlendingMode,
            RequiresFullOpacityHandling = RequiresFullOpacityHandling ?? other.RequiresFullOpacityHandling,
        };
    }

    public readonly partial struct TextOptions
    {
        public static TextOptions GetTextOptions(Visual visual) => visual.Options?.Text ?? default;

        public static void SetTextOptions(Visual visual, TextOptions value)
        {
            (visual.Options ??= new VisualOptions()).Text = value;
            FerroImports.VisualTextOptions(visual.FerroHandle, (int)value.TextRenderingMode, (int)value.TextHintingMode, (int)value.BaselinePixelAlignment);
        }

        public static BaselinePixelAlignment GetBaselinePixelAlignment(Visual visual) => GetTextOptions(visual).BaselinePixelAlignment;
        public static void SetBaselinePixelAlignment(Visual visual, BaselinePixelAlignment value) => SetTextOptions(visual, GetTextOptions(visual) with { BaselinePixelAlignment = value });
        public static TextHintingMode GetTextHintingMode(Visual visual) => GetTextOptions(visual).TextHintingMode;
        public static void SetTextHintingMode(Visual visual, TextHintingMode value) => SetTextOptions(visual, GetTextOptions(visual) with { TextHintingMode = value });
        public static TextRenderingMode GetTextRenderingMode(Visual visual) => GetTextOptions(visual).TextRenderingMode;
        public static void SetTextRenderingMode(Visual visual, TextRenderingMode value) => SetTextOptions(visual, GetTextOptions(visual) with { TextRenderingMode = value });

        public TextOptions MergeWith(TextOptions other) => new()
        {
            TextRenderingMode = TextRenderingMode == TextRenderingMode.Unspecified ? other.TextRenderingMode : TextRenderingMode,
            TextHintingMode = TextHintingMode == TextHintingMode.Unspecified ? other.TextHintingMode : TextHintingMode,
            BaselinePixelAlignment = BaselinePixelAlignment == BaselinePixelAlignment.Unspecified ? other.BaselinePixelAlignment : BaselinePixelAlignment,
        };
    }

    /// <summary>How an element draws, where it says so.</summary>
    internal sealed class VisualOptions
    {
        internal RenderOptions Render;
        internal TextOptions Text;
    }
}

namespace Avalonia.Input
{
    public static partial class InputExtensions
    {
        private static bool Takes(Visual visual, bool enabledOnly)
            => visual is InputElement { IsVisible: true, IsHitTestVisible: true } input && (!enabledOnly || input.IsEffectivelyEnabled);

        public static IEnumerable<IInputElement> GetInputElementsAt(this IInputElement element, Point p) => element.GetInputElementsAt(p, true);

        public static IEnumerable<IInputElement> GetInputElementsAt(this IInputElement element, Point p, bool enabledElementsOnly = true)
            => element is Visual visual ? visual.GetVisualsAt(p, hit => Takes(hit, enabledElementsOnly)).OfType<IInputElement>() : Array.Empty<IInputElement>();

        public static IEnumerable<GeometryHitTestResult> GetInputElementsAt(this IInputElement element, Geometry geometry, bool enabledElementsOnly = true)
            => element is Visual visual ? visual.GetVisualsAt(geometry, hit => Takes(hit, enabledElementsOnly)) : Array.Empty<GeometryHitTestResult>();

        public static IInputElement? InputHitTest(this IInputElement element, Point p) => element.GetInputElementsAt(p, true).FirstOrDefault();
        public static IInputElement? InputHitTest(this IInputElement element, Point p, bool enabledElementsOnly = true) => element.GetInputElementsAt(p, enabledElementsOnly).FirstOrDefault();
        public static GeometryHitTestResult? InputHitTest(this IInputElement element, Geometry geometry, bool enabledElementsOnly = true) => element.GetInputElementsAt(geometry, enabledElementsOnly).FirstOrDefault();
        public static IInputElement? InputHitTest(this IInputElement element, Point p, Func<Visual, bool> filter) => element.InputHitTest(p, filter, true);

        public static IInputElement? InputHitTest(this IInputElement element, Point p, Func<Visual, bool> filter, bool enabledElementsOnly = true)
            => element is Visual visual ? visual.GetVisualsAt(p, hit => Takes(hit, enabledElementsOnly) && filter(hit)).OfType<IInputElement>().FirstOrDefault() : null;

        public static IInputElement? InputHitTest(this IInputElement element, Geometry geometry, Func<Visual, bool> filter, bool enabledElementsOnly = true)
            => element is Visual visual ? visual.GetVisualsAt(geometry, hit => Takes(hit, enabledElementsOnly) && filter(hit)).Select(hit => hit.VisualHit).OfType<IInputElement>().FirstOrDefault() : null;
    }
}

namespace Avalonia.Utilities
{
    public static partial class TypeUtilities
    {
        public static bool IsNumeric(Type type)
            => (Nullable.GetUnderlyingType(type) ?? type) is { IsEnum: false } plain && Type.GetTypeCode(plain) is >= TypeCode.SByte and <= TypeCode.Decimal;
    }
}

namespace Avalonia.LogicalTree
{
    public partial class ChildIndexChangedEventArgs
    {
        private ChildIndexChangedEventArgs(ChildIndexChangedAction action) => (Action, Index) = (action, -1);
        public static ChildIndexChangedEventArgs ChildIndexesReset { get; } = new(ChildIndexChangedAction.ChildIndexesReset);
        public static ChildIndexChangedEventArgs TotalCountChanged { get; } = new(ChildIndexChangedAction.TotalCountChanged);
    }
}

namespace Avalonia.Platform.Storage
{
    public sealed partial class FilePickerFileType
    {
        public override string ToString() => Name;
    }
}

namespace Avalonia.Media.Fonts
{
    /// <summary>The fonts among the assets of an application, which FerroUI gets as a collection when a family of them is first used.</summary>
    internal static class AssetFonts
    {
        private static readonly System.Collections.Generic.Dictionary<Uri, string?> s_collections = new();

        /// <summary>The collection of the fonts a path leads to: null for the fonts of the system. <paramref name="isFinal"/> becomes
        /// false where FerroUI does not run yet.</summary>
        internal static string? CollectionOf(string? path, Uri? baseUri, ref bool isFinal)
        {
            if (path is null || path.StartsWith("fonts:", StringComparison.OrdinalIgnoreCase)) return path;
            if (!Uri.TryCreate(path, UriKind.RelativeOrAbsolute, out var source) || !source.IsAbsoluteUri && (baseUri is null || !Uri.TryCreate(baseUri, source, out source))) return null;
            if (!FerroUI.Avalonia.Interop.FerroNative.IsAvailable || !FerroUI.Avalonia.Interop.FerroNative.IsUiThread) { isFinal = false; return null; }
            if (s_collections.TryGetValue(source, out var known)) return known;
            return s_collections[source] = Register(source);
        }

        private static string? Register(Uri source)
        {
            var key = $"fonts:assets{s_collections.Count}";
            bool any = false;
            foreach (var asset in AssetsOf(source))
            {
                using var stream = Platform.AssetLoader.Open(asset);
                var bytes = new System.IO.MemoryStream();
                stream.CopyTo(bytes);
                any |= FerroUI.Avalonia.Interop.FerroNative.AddFontBytes(key, bytes.GetBuffer().AsSpan(0, (int)bytes.Length));
            }
            // The Inter of the package is built into FerroUI.
            return any ? key : source.Host.Equals("avalonia.fonts.inter", StringComparison.OrdinalIgnoreCase) ? "fonts:Inter" : null;
        }

        /// <summary>The fonts in a folder, those whose name begins as <c>Name*.ttf</c> does, or one file.</summary>
        private static System.Collections.Generic.List<Uri> AssetsOf(Uri source)
        {
            static bool IsFont(string name) => System.IO.Path.GetExtension(name).ToLowerInvariant() is ".ttf" or ".otf" or ".ttc";
            try
            {
                if (!IsFont(source.AbsolutePath)) return Platform.AssetLoader.GetAssets(source, null).Where(asset => IsFont(asset.AbsolutePath)).ToList();
                if (!source.AbsolutePath.Contains('*')) return Platform.AssetLoader.Exists(source) ? [source] : [];
                var text = source.AbsoluteUri;
                var (folder, start) = (new Uri(text[..(text.LastIndexOf('/') + 1)]), source.AbsolutePath[..source.AbsolutePath.IndexOf('*')]);
                return Platform.AssetLoader.GetAssets(folder, null).Where(asset => IsFont(asset.AbsolutePath) && asset.AbsolutePath.StartsWith(start, StringComparison.OrdinalIgnoreCase)).ToList();
            }
            catch (System.IO.IOException) { return []; }
        }
    }
}
