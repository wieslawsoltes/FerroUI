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
    internal sealed class MappedObservable<TSource, TResult>(IObservable<TSource> source, Func<TSource, TResult> map) : IObservable<TResult>
    {
        public IDisposable Subscribe(IObserver<TResult> observer)
            => source.Subscribe(new AnonymousObserver<TSource>(value => observer.OnNext(map(value)), observer.OnError, observer.OnCompleted));
    }
}

namespace Avalonia.Media
{
    public readonly partial struct RenderOptions
    {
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
}
