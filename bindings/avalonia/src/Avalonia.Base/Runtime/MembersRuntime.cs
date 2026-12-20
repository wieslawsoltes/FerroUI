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
}

namespace Avalonia.Media
{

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

    /// <summary>How an element draws, where it says so.</summary>
    internal sealed class VisualOptions
    {
        internal RenderOptions Render;
        internal TextOptions Text;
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

namespace Avalonia.Media
{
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
}
