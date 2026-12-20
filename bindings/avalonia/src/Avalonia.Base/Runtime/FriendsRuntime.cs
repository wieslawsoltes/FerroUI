#nullable enable
using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using System.Text;
using Avalonia.Data;
using Avalonia.Data.Core;
using Avalonia.Data.Core.Plugins;
using Avalonia.Input;
using Avalonia.Media;

// What no application sees but the libraries that the official assemblies name as friends do: the data grid above all.
// The check `--check-references` of the generator lists what such a library asks for.

namespace Avalonia
{
    internal static class EnumExtensions
    {
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public static bool HasAllFlags<T>(this T value, T flags) where T : unmanaged, Enum => (Bits(value) & Bits(flags)) == Bits(flags);

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public static bool HasAnyFlag<T>(this T value, T flags) where T : unmanaged, Enum => (Bits(value) & Bits(flags)) != 0;

        private static ulong Bits<T>(T value) where T : unmanaged => Unsafe.SizeOf<T>() switch
        {
            1 => Unsafe.BitCast<T, byte>(value),
            2 => Unsafe.BitCast<T, ushort>(value),
            4 => Unsafe.BitCast<T, uint>(value),
            _ => Unsafe.BitCast<T, ulong>(value),
        };
    }

    public abstract partial class AvaloniaProperty
    {
        /// <summary>What a property of its own tells before and after a change; none has it here.</summary>
        internal Action<AvaloniaObject, bool>? Notifying => null;
    }

    public partial class Visual
    {
        internal bool IsAttachedToVisualTree => VisualRoot != null;
    }
}

namespace Avalonia.Utilities
{
    internal static class MathUtilities
    {
        internal const double DoubleEpsilon = 2.2204460492503131e-016;
        private const float FloatEpsilon = 1.192092896e-07F;

        // Infinities are equal before they are near.
        public static bool AreClose(double value1, double value2) => value1 == value2 || AreClose(value1, value2, (Math.Abs(value1) + Math.Abs(value2) + 10.0) * DoubleEpsilon);
        public static bool AreClose(double value1, double value2, double eps) => value1 == value2 || Math.Abs(value1 - value2) < eps;
        public static bool AreClose(float value1, float value2) => value1 == value2 || Math.Abs(value1 - value2) < (Math.Abs(value1) + Math.Abs(value2) + 10.0f) * FloatEpsilon;
        public static bool LessThan(double value1, double value2) => value1 < value2 && !AreClose(value1, value2);
        public static bool LessThan(float value1, float value2) => value1 < value2 && !AreClose(value1, value2);
        public static bool GreaterThan(double value1, double value2) => value1 > value2 && !AreClose(value1, value2);
        public static bool GreaterThan(float value1, float value2) => value1 > value2 && !AreClose(value1, value2);
        public static bool LessThanOrClose(double value1, double value2) => value1 < value2 || AreClose(value1, value2);
        public static bool LessThanOrClose(float value1, float value2) => value1 < value2 || AreClose(value1, value2);
        public static bool GreaterThanOrClose(double value1, double value2) => value1 > value2 || AreClose(value1, value2);
        public static bool GreaterThanOrClose(float value1, float value2) => value1 > value2 || AreClose(value1, value2);
        public static bool IsOne(double value) => Math.Abs(value - 1.0) < 10.0 * DoubleEpsilon;
        public static bool IsOne(float value) => Math.Abs(value - 1.0f) < 10.0f * FloatEpsilon;
        public static bool IsZero(double value) => Math.Abs(value) < 10.0 * DoubleEpsilon;
        public static bool IsZero(float value) => Math.Abs(value) < 10.0f * FloatEpsilon;
        public static double Clamp(double val, double min, double max) => Between(val, min, max);
        public static decimal Clamp(decimal val, decimal min, decimal max) => Between(val, min, max);
        public static int Clamp(int val, int min, int max) => Between(val, min, max);
        public static float Clamp(float value, float min, float max) => Math.Min(Math.Max(value, Math.Min(min, max)), Math.Max(min, max));
        public static double Deg2Rad(double angle) => angle * (Math.PI / 180d);
        public static double Grad2Rad(double angle) => angle * (Math.PI / 200d);
        public static double Turn2Rad(double angle) => angle * 2 * Math.PI;
        public static Point GetEllipsePoint(Point centre, double radiusX, double radiusY, double angle) => new(radiusX * Math.Cos(angle) + centre.X, radiusY * Math.Sin(angle) + centre.Y);
        public static (double min, double max) GetMinMax(double a, double b) => a < b ? (a, b) : (b, a);
        public static (double min, double max) GetMinMaxFromDelta(double initialValue, double delta) => GetMinMax(initialValue, initialValue + delta);
        internal static bool IsNegativeOrNonFinite(double d) => !(d >= 0) || double.IsInfinity(d) || double.IsNegative(d);

        private static T Between<T>(T value, T min, T max) where T : System.Numerics.INumber<T>
            => min > max ? throw new ArgumentException($"{min} cannot be greater than {max}.") : value < min ? min : value > max ? max : value;
    }

    internal static class StringBuilderCache
    {
        [ThreadStatic] private static StringBuilder? s_kept;

        public static StringBuilder Acquire(int capacity = 16)
        {
            if (s_kept is not { } kept || capacity > kept.Capacity) return new StringBuilder(capacity);
            s_kept = null;
            return kept.Clear();
        }

        public static void Release(StringBuilder builder) { if (builder.Capacity <= 360) s_kept = builder; }

        public static string GetStringAndRelease(StringBuilder builder)
        {
            var text = builder.ToString();
            Release(builder);
            return text;
        }
    }
}

namespace Avalonia.Reactive
{
    internal static class Disposable
    {
        public static IDisposable Empty { get; } = new Action0(null);
        public static IDisposable Create(Action dispose) => new Action0(dispose);

        private sealed class Action0(Action? dispose) : IDisposable
        {
            private Action? _dispose = dispose;
            public void Dispose() => System.Threading.Interlocked.Exchange(ref _dispose, null)?.Invoke();
        }
    }

    internal sealed class CompositeDisposable : IDisposable
    {
        private List<IDisposable>? _parts;

        public CompositeDisposable(int capacity) => _parts = new(capacity);
        public CompositeDisposable(params IDisposable[] disposables) => _parts = new(disposables);

        public bool IsDisposed => _parts == null;
        public int Count => _parts?.Count ?? 0;

        public void Add(IDisposable item)
        {
            if (_parts != null) _parts.Add(item);
            else item.Dispose();
        }

        public void Dispose()
        {
            if (_parts is not { } parts) return;
            _parts = null;
            foreach (var part in parts) part.Dispose();
        }
    }

    internal static class Observable
    {
        public static IDisposable Subscribe<T>(this IObservable<T> source, Action<T> action) => source.Subscribe(new Next<T>(action));
        public static IObservable<T> Create<T>(Func<IObserver<T>, IDisposable> subscribe) => new Made<T>(subscribe);
        public static IObservable<T> Return<T>(T value) => Create<T>(observer => { observer.OnNext(value); observer.OnCompleted(); return Disposable.Empty; });
        public static IObservable<T> Empty<T>() => Create<T>(observer => { observer.OnCompleted(); return Disposable.Empty; });
        /// <summary>One value that does not end.</summary>
        public static IObservable<T> SingleValue<T>(T value) => Create<T>(observer => { observer.OnNext(value); return Disposable.Empty; });
        public static IObservable<TResult> Select<T, TResult>(this IObservable<T> source, Func<T, TResult> selector) => Through<T, TResult>(source, (value, outer) => outer.OnNext(selector(value)));
        public static IObservable<T> Where<T>(this IObservable<T> source, Func<T, bool> predicate) => Through<T, T>(source, (value, outer) => { if (predicate(value)) outer.OnNext(value); });
        public static IObservable<T> StartWith<T>(this IObservable<T> source, T value) => Create<T>(observer => { observer.OnNext(value); return source.Subscribe(observer); });
        private static IObservable<TResult> Through<T, TResult>(IObservable<T> source, Action<T, IObserver<TResult>> next)
            => Create<TResult>(outer => source.Subscribe(new Next<T>(value => next(value, outer), outer.OnError, outer.OnCompleted)));

        public static IObservable<T> Skip<T>(this IObservable<T> source, int skipCount) => Create<T>(outer =>
        {
            int left = skipCount;
            return source.Subscribe(new Next<T>(value => { if (left > 0) left--; else outer.OnNext(value); }, outer.OnError, outer.OnCompleted));
        });

        public static IObservable<T> Take<T>(this IObservable<T> source, int takeCount) => takeCount <= 0 ? Empty<T>() : Create<T>(outer =>
        {
            int left = takeCount;
            return source.Subscribe(new Next<T>(value =>
            {
                if (left == 0) return;
                left--;
                outer.OnNext(value);
                if (left == 0) outer.OnCompleted();
            }, outer.OnError, outer.OnCompleted));
        });

        public static IObservable<T> Switch<T>(this IObservable<IObservable<T>> sources) => Create<T>(outer =>
        {
            IDisposable? current = null;
            var all = sources.Subscribe(new Next<IObservable<T>>(source =>
            {
                current?.Dispose();
                current = source.Subscribe(new Next<T>(outer.OnNext, outer.OnError, null));
            }, outer.OnError, outer.OnCompleted));
            return Disposable.Create(() => { all.Dispose(); current?.Dispose(); });
        });

        public static IObservable<TResult> CombineLatest<TFirst, TSecond, TResult>(this IObservable<TFirst> first, IObservable<TSecond> second, Func<TFirst, TSecond, TResult> resultSelector) => Create<TResult>(outer =>
        {
            (bool Is, TFirst Value) left = default;
            (bool Is, TSecond Value) right = default;
            void Say() { if (left.Is && right.Is) outer.OnNext(resultSelector(left.Value, right.Value)); }
            var one = first.Subscribe(new Next<TFirst>(value => { left = (true, value); Say(); }, outer.OnError, null));
            var other = second.Subscribe(new Next<TSecond>(value => { right = (true, value); Say(); }, outer.OnError, null));
            return Disposable.Create(() => { one.Dispose(); other.Dispose(); });
        });

        private sealed class Made<T>(Func<IObserver<T>, IDisposable> subscribe) : IObservable<T>
        {
            public IDisposable Subscribe(IObserver<T> observer) => subscribe(observer);
        }

        private sealed class Next<T>(Action<T> next, Action<Exception>? error = null, Action? completed = null) : IObserver<T>
        {
            public void OnNext(T value) => next(value);
            public void OnCompleted() => completed?.Invoke();
            public void OnError(Exception e)
            {
                if (error != null) error(e);
                else System.Runtime.ExceptionServices.ExceptionDispatchInfo.Throw(e);
            }
        }
    }

    internal sealed class LightweightSubject<T> : IObservable<T>, IObserver<T>
    {
        private IObserver<T>[] _observers = Array.Empty<IObserver<T>>();

        public IDisposable Subscribe(IObserver<T> observer)
        {
            _observers = [.. _observers, observer];
            return Disposable.Create(() => _observers = Array.FindAll(_observers, known => !ReferenceEquals(known, observer)));
        }

        public void OnNext(T value) { foreach (var observer in _observers) observer.OnNext(value); }
        public void OnCompleted() { foreach (var observer in _observers) observer.OnCompleted(); }
        public void OnError(Exception error) { foreach (var observer in _observers) observer.OnError(error); }
    }
}

namespace Avalonia.Media
{
    internal interface IMutableBrush : IBrush
    {
        internal IImmutableBrush ToImmutable();
    }

    public abstract partial class Brush : IMutableBrush
    {
        IImmutableBrush IMutableBrush.ToImmutable() => this switch
        {
            GradientBrush gradient => gradient.ToImmutable(),
            ISolidColorBrush solid => new Immutable.ImmutableSolidColorBrush(solid),
            _ => throw new NotSupportedException($"A {GetType().Name} has no form that does not change."),
        };
    }
}

namespace Avalonia.PropertyStore
{
    internal interface IValueEntry
    {
        AvaloniaProperty Property { get; }
        bool HasValue();
        object? GetValue();
        bool GetDataValidationState(out BindingValueType state, out Exception? error);
        void Unsubscribe();
    }
}

namespace Avalonia.Input
{
    public partial interface IInputRoot
    {
        internal IInputElement? PointerOverElement { get => Hovered(FocusRoot); set { } }

        private static IInputElement? Hovered(InputElement? at)
        {
            if (at is not { IsPointerOver: true }) return null;
            foreach (var child in at.VisualChildren)
                if (child is InputElement { IsPointerOver: true } inner) return Hovered(inner);
            return at;
        }
    }

    public partial class FocusManager
    {
        internal static FocusManager? GetFocusManager(IInputElement? element)
            => (element as Visual)?.VisualRoot is InputElement root ? new FocusManager(root) : null;
    }
}

namespace Avalonia.Data
{
    internal interface ICompiledBindingPathElement { }

    internal class PropertyElement(IPropertyInfo property) : ICompiledBindingPathElement
    {
        public IPropertyInfo Property => property;
    }

    internal sealed class OtherElement : ICompiledBindingPathElement { }

    public partial class CompiledBindingPath
    {
        internal IReadOnlyList<ICompiledBindingPathElement> Elements
            => Steps?.ConvertAll(step => step.Info is { } info ? new PropertyElement(info) : (ICompiledBindingPathElement)new OtherElement()) ?? new();
    }
}

namespace Avalonia.Data.Core
{
    public abstract partial class UntypedBindingExpressionBase : PropertyStore.IValueEntry
    {
        private protected object? _value = AvaloniaProperty.UnsetValue;
        private protected Exception? _error;
        private protected BindingErrorType _errorType;

        protected internal UntypedBindingExpressionBase() { }

        public BindingErrorType ErrorType => _errorType;
        public bool IsRunning { get; private protected set; }
        public Type TargetType => TargetProperty?.PropertyType ?? typeof(object);
        public object? GetValue() => _value;
        public object? GetValueOrDefault() => ReferenceEquals(_value, AvaloniaProperty.UnsetValue) ? null : _value;

        /// <summary>Writes a value to the source without the target.</summary>
        internal virtual bool WriteValueToSource(object? value) => false;

        AvaloniaProperty PropertyStore.IValueEntry.Property => TargetProperty;
        bool PropertyStore.IValueEntry.HasValue() => !ReferenceEquals(_value, AvaloniaProperty.UnsetValue);
        object? PropertyStore.IValueEntry.GetValue() => _value;
        void PropertyStore.IValueEntry.Unsubscribe() => Dispose();
        bool PropertyStore.IValueEntry.GetDataValidationState(out BindingValueType state, out Exception? error)
        {
            error = _error;
            state = _errorType switch { BindingErrorType.DataValidationError => BindingValueType.DataValidationError, BindingErrorType.Error => BindingValueType.BindingError, _ => BindingValueType.Value };
            return _errorType != BindingErrorType.None;
        }
    }
}

namespace Avalonia.Data.Core.Plugins
{
    internal interface IPropertyAccessorPlugin
    {
        bool Match(object obj, string propertyName);
        IPropertyAccessor? Start(WeakReference<object?> reference, string propertyName);
    }

    internal sealed class PropertyError(BindingNotification error) : IPropertyAccessor
    {
        public Type? PropertyType => null;
        public object? Value => error;
        public void Dispose() { }
        public bool SetValue(object? value, BindingPriority priority) => false;
        public void Subscribe(Action<object?> listener) => listener(error);
        public void Unsubscribe() { }
    }

    /// <summary>Other ways to read the members of data, which a library adds.</summary>
    internal static class BindingPlugins
    {
        private static readonly List<IPropertyAccessorPlugin> s_accessors = new();
        public static IList<IPropertyAccessorPlugin> PropertyAccessors => s_accessors;

        /// <summary>The accessor of a member that a library knows to read.</summary>
        public static IPropertyAccessor? AccessorOf(object source, string member)
        {
            foreach (var plugin in s_accessors)
                if (plugin.Match(source, member)) return plugin.Start(new WeakReference<object?>(source), member);
            return null;
        }
    }
}
