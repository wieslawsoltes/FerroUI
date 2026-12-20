#nullable enable
using System;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.ComponentModel;
using System.Globalization;
using System.Linq;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Threading.Tasks;
using System.Windows.Input;
using Avalonia.Data;
using Avalonia.Media.Imaging;
using Avalonia.Platform.Storage;

namespace Avalonia.Diagnostics
{
    public sealed partial class AvaloniaPropertyValue
    {
        internal AvaloniaPropertyValue(AvaloniaProperty property, object? value, BindingPriority priority, string? diagnostic, bool isOverriddenCurrentValue)
        {
            Property = property;
            Value = value;
            Priority = priority;
            Diagnostic = diagnostic;
            IsOverriddenCurrentValue = isOverriddenCurrentValue;
        }

        internal AvaloniaPropertyValue()
        {
            Property = null!;
        }

        public AvaloniaProperty Property { get; }
        public object? Value { get; }
        public BindingPriority Priority { get; }
        public string? Diagnostic { get; }
        public bool IsOverriddenCurrentValue { get; }
    }

    public static partial class AvaloniaObjectExtensions
    {
        public static AvaloniaPropertyValue GetDiagnostic(this AvaloniaObject o, AvaloniaProperty property)
        {
            if (o is null) throw new ArgumentNullException(nameof(o));
            if (property is null) throw new ArgumentNullException(nameof(property));
            return o.GetDiagnosticCore(property);
        }
    }
}

namespace Avalonia.Input
{
    public sealed partial class DataTransfer
    {
        private readonly List<DataTransferItem> _items = new();

        public DataTransfer() { }

        public IReadOnlyList<DataFormat> Formats
        {
            get
            {
                var set = new List<DataFormat>();
                foreach (var item in _items)
                {
                    foreach (var f in item.Formats)
                    {
                        if (!set.Contains(f)) set.Add(f);
                    }
                }
                return set;
            }
        }

        public IReadOnlyList<DataTransferItem> Items => _items;
        IReadOnlyList<IDataTransferItem> IDataTransfer.Items => _items;
        IReadOnlyList<IAsyncDataTransferItem> IAsyncDataTransfer.Items => _items;

        public void Add(DataTransferItem item)
        {
            if (item is null) throw new ArgumentNullException(nameof(item));
            _items.Add(item);
        }

        void IDisposable.Dispose() { }
    }

    public sealed partial class DataTransferItem
    {
        private readonly List<(DataFormat Format, Func<object?> Getter)> _entries = new();

        public DataTransferItem() { }

        public IReadOnlyList<DataFormat> Formats => _entries.Select(e => e.Format).ToList();

        public static DataTransferItem Create<T>(DataFormat<T> format, T value) where T : class
        {
            var item = new DataTransferItem();
            item.Set(format, value);
            return item;
        }

        public static DataTransferItem Create<T>(DataFormat<T> format, Func<T> getValue) where T : class
        {
            var item = new DataTransferItem();
            item.Set(format, getValue);
            return item;
        }

        public static DataTransferItem CreateFile(IStorageItem value) => Create(DataFormat.File, value);
        public static DataTransferItem CreateText(string value) => Create(DataFormat.Text, value);

        public void Set<T>(DataFormat<T> format, T value) where T : class
        {
            if (format is null) throw new ArgumentNullException(nameof(format));
            SetInternal(format, () => value);
        }

        public void Set<T>(DataFormat<T> format, Func<T> getValue) where T : class
        {
            if (format is null) throw new ArgumentNullException(nameof(format));
            if (getValue is null) throw new ArgumentNullException(nameof(getValue));
            SetInternal(format, () => getValue());
        }

        private void SetInternal(DataFormat format, Func<object?> getter)
        {
            for (int i = 0; i < _entries.Count; i++)
            {
                if (_entries[i].Format.Equals(format))
                {
                    _entries[i] = (format, getter);
                    return;
                }
            }
            _entries.Add((format, getter));
        }

        public void SetBitmap(Bitmap value) => Set(DataFormat.Bitmap, value);
        public void SetFile(IStorageItem value) => Set(DataFormat.File, value);
        public void SetText(string value) => Set(DataFormat.Text, value);

        public object? TryGetRaw(DataFormat format)
        {
            if (format is null) throw new ArgumentNullException(nameof(format));
            for (int i = 0; i < _entries.Count; i++)
            {
                if (_entries[i].Format.Equals(format))
                    return _entries[i].Getter();
            }
            return null;
        }

        Task<object?> IAsyncDataTransferItem.TryGetRawAsync(DataFormat format) => Task.FromResult(TryGetRaw(format));
    }

    public static partial class DataTransferExtensions
    {
        public static bool Contains(this IDataTransfer dataTransfer, DataFormat format)
            => dataTransfer.Formats.Contains(format);

        public static IEnumerable<IDataTransferItem> GetItems(this IDataTransfer dataTransfer, DataFormat format)
            => dataTransfer.Items.Where(i => i.Formats.Contains(format));

        public static Bitmap? TryGetBitmap(this IDataTransfer dataTransfer) => dataTransfer.TryGetValue(DataFormat.Bitmap);
        public static IStorageItem? TryGetFile(this IDataTransfer dataTransfer) => dataTransfer.TryGetValue(DataFormat.File);
        public static IStorageItem[]? TryGetFiles(this IDataTransfer dataTransfer) => dataTransfer.TryGetValues(DataFormat.File);
        public static string? TryGetText(this IDataTransfer dataTransfer) => dataTransfer.TryGetValue(DataFormat.Text);

        public static T? TryGetValue<T>(this IDataTransfer dataTransfer, DataFormat<T> format) where T : class
        {
            foreach (var item in dataTransfer.Items)
            {
                if (item.TryGetRaw(format) is T v) return v;
            }
            return null;
        }

        public static T[]? TryGetValues<T>(this IDataTransfer dataTransfer, DataFormat<T> format) where T : class
        {
            var list = new List<T>();
            foreach (var item in dataTransfer.Items)
            {
                if (item.TryGetRaw(format) is T v) list.Add(v);
            }
            return list.Count > 0 ? list.ToArray() : null;
        }
    }

    public static partial class DataTransferItemExtensions
    {
        public static bool Contains(this IDataTransferItem dataTransferItem, DataFormat format)
            => dataTransferItem.Formats.Contains(format);
        public static Bitmap? TryGetBitmap(this IDataTransferItem dataTransferItem) => dataTransferItem.TryGetValue(DataFormat.Bitmap);
        public static IStorageItem? TryGetFile(this IDataTransferItem dataTransferItem) => dataTransferItem.TryGetValue(DataFormat.File);
        public static string? TryGetText(this IDataTransferItem dataTransferItem) => dataTransferItem.TryGetValue(DataFormat.Text);
        public static T? TryGetValue<T>(this IDataTransferItem dataTransferItem, DataFormat<T> format) where T : class
            => dataTransferItem.TryGetRaw(format) as T;
    }
}

namespace Avalonia.Animation
{
    public partial struct IterationCount
    {
        public static IterationCount Infinite => new(0, IterationType.Infinite);

        public IterationCount(ulong value) : this(value, IterationType.Many) { }

        public IterationCount(ulong value, IterationType type)
        {
            Value = type == IterationType.Infinite ? 0 : value;
            RepeatType = type;
        }

        public ulong Value { get; }
        public IterationType RepeatType { get; }
        public bool IsInfinite => RepeatType == IterationType.Infinite;

        public static IterationCount Parse(string s)
        {
            if (s is null) throw new ArgumentNullException(nameof(s));
            var trimmed = s.Trim();
            if (trimmed.Equals("INFINITE", StringComparison.OrdinalIgnoreCase))
                return Infinite;
            if (ulong.TryParse(trimmed, NumberStyles.Integer, CultureInfo.InvariantCulture, out var val))
                return new IterationCount(val);
            throw new FormatException($"Invalid IterationCount: '{s}'");
        }

        public bool Equals(IterationCount other) => RepeatType == other.RepeatType && (IsInfinite || Value == other.Value);
        public override bool Equals(object? o) => o is IterationCount ic && Equals(ic);
        public override int GetHashCode() => IsInfinite ? (int)IterationType.Infinite : HashCode.Combine(Value, RepeatType);
        public override string ToString() => IsInfinite ? "Infinite" : Value.ToString(CultureInfo.InvariantCulture);
        public static bool operator ==(IterationCount a, IterationCount b) => a.Equals(b);
        public static bool operator !=(IterationCount rc1, IterationCount rc2) => !rc1.Equals(rc2);
    }
}

namespace Avalonia.Data.Core
{
    public partial class ClrPropertyInfo
    {
        private readonly Func<object, object?>? _getter;
        private readonly Action<object, object?>? _setter;

        public ClrPropertyInfo(string name, Func<object, object?>? getter, Action<object, object?>? setter, Type propertyType)
        {
            Name = name;
            _getter = getter;
            _setter = setter;
            PropertyType = propertyType;
        }

        protected internal ClrPropertyInfo()
        {
            Name = string.Empty;
            PropertyType = typeof(object);
        }

        public string Name { get; }
        public Type PropertyType { get; }
        public bool CanGet => _getter != null;
        public bool CanSet => _setter != null;

        public object? Get(object target)
        {
            if (_getter is null) throw new NotSupportedException($"Property {Name} doesn't have a getter.");
            return _getter(target);
        }

        public void Set(object target, object? value)
        {
            if (_setter is null) throw new NotSupportedException($"Property {Name} doesn't have a setter.");
            _setter(target, value);
        }
    }

    public partial class ClrPropertyInfo<TSource, TValue> where TSource : class
    {
        private readonly Func<TSource, TValue>? _getter;
        private readonly Action<TSource, TValue>? _setter;

        public ClrPropertyInfo(string name, Func<TSource, TValue>? getter, Action<TSource, TValue>? setter)
        {
            Name = name;
            _getter = getter;
            _setter = setter;
        }

        protected internal ClrPropertyInfo() { Name = string.Empty; }

        public string Name { get; }
        public Type PropertyType => typeof(TValue);
        public bool CanGet => _getter != null;
        public bool CanSet => _setter != null;

        public TValue Get(TSource target) => _getter is null ? throw new NotSupportedException() : _getter(target);
        public void Set(TSource target, TValue value) { if (_setter is null) throw new NotSupportedException(); _setter(target, value); }
        object? IPropertyInfo.Get(object target) => Get((TSource)target);
        void IPropertyInfo.Set(object target, object? value) => Set((TSource)target, (TValue)value!);
    }

    public partial class ReflectionClrPropertyInfo
    {
        public ReflectionClrPropertyInfo(PropertyInfo info)
            : base(
                info.Name,
                info.GetMethod != null ? target => info.GetValue(target) : null,
                info.SetMethod != null ? (target, value) => info.SetValue(target, value) : null,
                info.PropertyType)
        { }

        protected internal ReflectionClrPropertyInfo() : base() { }
    }
}

namespace Avalonia.Utilities
{
    public partial class WeakEvent
    {
        public WeakEvent() { }

        public static WeakEvent<TSender, TEventArgs> Register<TSender, TEventArgs>(
            Func<TSender, EventHandler<TEventArgs>, Action> subscribe)
            where TSender : class where TEventArgs : EventArgs
            => new(subscribe);

        public static WeakEvent<TSender, TEventArgs> Register<TSender, TEventArgs>(
            Action<TSender, EventHandler<TEventArgs>> subscribe,
            Action<TSender, EventHandler<TEventArgs>> unsubscribe)
            where TSender : class
            => new((t, h) => { subscribe(t, h); return () => unsubscribe(t, h); });

        public static WeakEvent<TSender, EventArgs> Register<TSender>(
            Action<TSender, EventHandler> subscribe,
            Action<TSender, EventHandler> unsubscribe)
            where TSender : class
            => new((t, h) =>
            {
                EventHandler wrapper = (s, e) => h(s, e);
                subscribe(t, wrapper);
                return () => unsubscribe(t, wrapper);
            });
    }

    public sealed partial class WeakEvent<TSender, TEventArgs> where TSender : class
    {
        private readonly Func<TSender, EventHandler<TEventArgs>, Action> _subscribe;
        private readonly ConditionalWeakTable<TSender, Subscription> _subscriptions = new();

        internal WeakEvent(Func<TSender, EventHandler<TEventArgs>, Action> subscribe)
        {
            _subscribe = subscribe;
        }

        internal WeakEvent()
        {
            _subscribe = static (_, _) => static () => { };
        }

        public void Subscribe(TSender target, IWeakEventSubscriber<TEventArgs> subscriber)
        {
            lock (_subscriptions)
            {
                if (!_subscriptions.TryGetValue(target, out var sub))
                {
                    sub = new Subscription(this, target);
                    _subscriptions.Add(target, sub);
                }
                sub.Add(subscriber);
            }
        }

        public void Unsubscribe(TSender target, IWeakEventSubscriber<TEventArgs> subscriber)
        {
            lock (_subscriptions)
            {
                if (_subscriptions.TryGetValue(target, out var sub))
                {
                    if (sub.Remove(subscriber))
                        _subscriptions.Remove(target);
                }
            }
        }

        private sealed class Subscription
        {
            private readonly WeakEvent<TSender, TEventArgs> _ev;
            private readonly WeakReference<TSender> _targetRef;
            private readonly List<WeakReference<IWeakEventSubscriber<TEventArgs>>> _list = new();
            private readonly Action _unsubscribe;

            public Subscription(WeakEvent<TSender, TEventArgs> ev, TSender target)
            {
                _ev = ev;
                _targetRef = new WeakReference<TSender>(target);
                _unsubscribe = ev._subscribe(target, OnEvent);
            }

            public void Add(IWeakEventSubscriber<TEventArgs> sub) => _list.Add(new WeakReference<IWeakEventSubscriber<TEventArgs>>(sub));

            public bool Remove(IWeakEventSubscriber<TEventArgs> sub)
            {
                for (int i = _list.Count - 1; i >= 0; i--)
                {
                    if (!_list[i].TryGetTarget(out var target) || ReferenceEquals(target, sub))
                        _list.RemoveAt(i);
                }
                if (_list.Count == 0)
                {
                    _unsubscribe();
                    return true;
                }
                return false;
            }

            private void OnEvent(object? sender, TEventArgs e)
            {
                IWeakEventSubscriber<TEventArgs>[] live;
                lock (_ev._subscriptions)
                {
                    var items = new List<IWeakEventSubscriber<TEventArgs>>(_list.Count);
                    for (int i = _list.Count - 1; i >= 0; i--)
                    {
                        if (_list[i].TryGetTarget(out var t)) items.Add(t);
                        else _list.RemoveAt(i);
                    }
                    if (_list.Count == 0)
                    {
                        _unsubscribe();
                        if (_targetRef.TryGetTarget(out var target))
                            _ev._subscriptions.Remove(target);
                        else if (sender is TSender ts)
                            _ev._subscriptions.Remove(ts);
                    }
                    items.Reverse();
                    live = items.ToArray();
                }
                foreach (var sub in live)
                    sub.OnEvent(sender!, _ev, e);
            }
        }
    }

    public sealed partial class WeakEventSubscriber<TEventArgs>
    {
        public WeakEventSubscriber() { }
        public event Action<object?, WeakEvent, TEventArgs>? Event;
        void IWeakEventSubscriber<TEventArgs>.OnEvent(object sender, WeakEvent ev, TEventArgs e)
            => Event?.Invoke(sender, ev, e);
    }

    public partial class WeakEvents
    {
        public static readonly WeakEvent<AvaloniaObject, AvaloniaPropertyChangedEventArgs> AvaloniaPropertyChanged =
            WeakEvent.Register<AvaloniaObject, AvaloniaPropertyChangedEventArgs>(
                (s, h) => s.PropertyChanged += h, (s, h) => s.PropertyChanged -= h);

        public static readonly WeakEvent<INotifyCollectionChanged, NotifyCollectionChangedEventArgs> CollectionChanged =
            WeakEvent.Register<INotifyCollectionChanged, NotifyCollectionChangedEventArgs>(
                (s, h) =>
                {
                    NotifyCollectionChangedEventHandler wrap = (sender, e) => h(sender, e);
                    s.CollectionChanged += wrap;
                    return () => s.CollectionChanged -= wrap;
                });

        public static readonly WeakEvent<ICommand, EventArgs> CommandCanExecuteChanged =
            WeakEvent.Register<ICommand>(
                (s, h) => s.CanExecuteChanged += h, (s, h) => s.CanExecuteChanged -= h);

        public static readonly WeakEvent<INotifyPropertyChanged, PropertyChangedEventArgs> ThreadSafePropertyChanged =
            WeakEvent.Register<INotifyPropertyChanged, PropertyChangedEventArgs>(
                (s, h) =>
                {
                    PropertyChangedEventHandler wrap = (sender, e) => h(sender, e);
                    s.PropertyChanged += wrap;
                    return () => s.PropertyChanged -= wrap;
                });

        public WeakEvents() { }
    }

    public static partial class WeakEventHandlerManager
    {
        /// <summary>The events of a target that someone listens to, with those who do.</summary>
        private static readonly ConditionalWeakTable<object, Dictionary<(string, Type), Listeners>> s_listeners = new();

        private abstract class Listeners;

        /// <summary>The one handler of an event: it calls the listeners that are alive, and leaves the event without any.</summary>
        private sealed class Listeners<TEventArgs> : Listeners where TEventArgs : EventArgs
        {
            private readonly List<(WeakReference? Target, MethodInfo Method, Action<object?, object?, TEventArgs> Call)> _all = new();
            private static readonly Dictionary<MethodInfo, Action<object?, object?, TEventArgs>> s_calls = new();
            private readonly WeakReference _source;
            private readonly EventInfo _event;
            private readonly Delegate _handler;

            internal Listeners(object source, EventInfo @event)
            {
                (_source, _event) = (new WeakReference(source), @event);
                _handler = Delegate.CreateDelegate(@event.EventHandlerType!, this, ((Action<object?, TEventArgs>)Raise).Method);
                @event.AddMethod!.Invoke(source, new object?[] { _handler });
            }

            internal bool IsEmpty => _all.Count == 0;

            internal void Add(EventHandler<TEventArgs> listener)
            {
                if (!s_calls.TryGetValue(listener.Method, out var call)) s_calls[listener.Method] = call = CallOf(listener.Method);
                _all.Add((listener.Target is { } target ? new WeakReference(target) : null, listener.Method, call));
            }

            internal void Remove(EventHandler<TEventArgs> listener)
            {
                _all.RemoveAll(one => ReferenceEquals(one.Target?.Target, listener.Target) && one.Method == listener.Method);
                LeaveWhenEmpty();
            }

            private void Raise(object? sender, TEventArgs e)
            {
                bool gone = false;
                foreach (var (target, _, call) in _all.ToArray())
                    if (target is null) call(null, sender, e);
                    else if (target.Target is { } alive) call(alive, sender, e);
                    else gone = true;
                if (!gone) return;
                _all.RemoveAll(one => one.Target is { IsAlive: false });
                LeaveWhenEmpty();
            }

            private void LeaveWhenEmpty()
            {
                if (_all.Count == 0 && _source.Target is { } source) _event.RemoveMethod!.Invoke(source, new object?[] { _handler });
            }

            /// <summary>A call of a method of any class without its reflection.</summary>
            private static Action<object?, object?, TEventArgs> CallOf(MethodInfo method)
            {
                if (method.IsStatic)
                {
                    var call = method.CreateDelegate<Action<object?, TEventArgs>>();
                    return (_, sender, e) => call(sender, e);
                }
                return (Action<object?, object?, TEventArgs>)typeof(Listeners<TEventArgs>).GetMethod(nameof(CallOn), BindingFlags.NonPublic | BindingFlags.Static)!
                    .MakeGenericMethod(method.DeclaringType!.IsValueType ? typeof(object) : method.DeclaringType).Invoke(null, new object?[] { method })!;
            }

            private static Action<object?, object?, TEventArgs> CallOn<T>(MethodInfo method) where T : class
            {
                var call = method.CreateDelegate<Action<T, object?, TEventArgs>>();
                return (target, sender, e) => call((T)target!, sender, e);
            }
        }

        public static void Subscribe<TTarget, TEventArgs, TSubscriber>(TTarget target, string eventName, EventHandler<TEventArgs> subscriber)
            where TEventArgs : EventArgs
            where TSubscriber : class
        {
            ArgumentNullException.ThrowIfNull(target);
            // The event of the type that is asked for: an interface has it where a class implements it out of sight.
            var known = s_listeners.GetOrCreateValue(target);
            lock (known)
            {
                if (!known.TryGetValue((eventName, typeof(TEventArgs)), out var listeners) || ((Listeners<TEventArgs>)listeners).IsEmpty)
                {
                    var found = typeof(TTarget).GetRuntimeEvents().FirstOrDefault(e => e.Name == eventName)
                        ?? target.GetType().GetRuntimeEvents().FirstOrDefault(e => e.Name == eventName)
                        ?? throw new ArgumentException($"The event {eventName} was not found on {target.GetType()}.");
                    known[(eventName, typeof(TEventArgs))] = listeners = new Listeners<TEventArgs>(target, found);
                }
                ((Listeners<TEventArgs>)listeners).Add(subscriber);
            }
        }

        public static void Unsubscribe<TEventArgs, TSubscriber>(object target, string eventName, EventHandler<TEventArgs> subscriber)
            where TEventArgs : EventArgs
            where TSubscriber : class
        {
            if (!s_listeners.TryGetValue(target, out var known)) return;
            lock (known)
                if (known.TryGetValue((eventName, typeof(TEventArgs)), out var listeners)) ((Listeners<TEventArgs>)listeners).Remove(subscriber);
        }
    }
}

namespace Avalonia.Logging
{
    public static partial class Logger
    {
        public static ILogSink? Sink { get; set; }

        public static bool IsEnabled(LogEventLevel level, string area)
            => Sink?.IsEnabled(level, area) == true;

        public static ParametrizedLogger? TryGet(LogEventLevel level, string area)
            => TryGet(level, area, out var logger) ? logger : null;

        public static bool TryGet(LogEventLevel level, string area, out ParametrizedLogger outLogger)
        {
            var sink = Sink;
            if (sink != null && sink.IsEnabled(level, area))
            {
                outLogger = new ParametrizedLogger(sink, level, area);
                return true;
            }
            outLogger = default;
            return false;
        }
    }

    public readonly partial struct ParametrizedLogger
    {
        private readonly ILogSink? _sink;
        private readonly LogEventLevel _level;
        private readonly string? _area;

        public ParametrizedLogger(ILogSink sink, LogEventLevel level, string area)
        {
            _sink = sink;
            _level = level;
            _area = area;
        }

        public bool IsValid => _sink != null;

        public void Log(object? source, string messageTemplate) => _sink?.Log(_level, _area!, source, messageTemplate);
        public void Log<T0>(object? source, string messageTemplate, T0 p0) => _sink?.Log(_level, _area!, source, messageTemplate, p0);
        public void Log<T0, T1>(object? source, string messageTemplate, T0 p0, T1 p1) => _sink?.Log(_level, _area!, source, messageTemplate, p0, p1);
        public void Log<T0, T1, T2>(object? source, string messageTemplate, T0 p0, T1 p1, T2 p2) => _sink?.Log(_level, _area!, source, messageTemplate, p0, p1, p2);
        public void Log<T0, T1, T2, T3>(object? source, string messageTemplate, T0 p0, T1 p1, T2 p2, T3 p3) => _sink?.Log(_level, _area!, source, messageTemplate, p0, p1, p2, p3);
        public void Log<T0, T1, T2, T3, T4>(object? source, string messageTemplate, T0 p0, T1 p1, T2 p2, T3 p3, T4 p4) => _sink?.Log(_level, _area!, source, messageTemplate, p0, p1, p2, p3, p4);
        public void Log<T0, T1, T2, T3, T4, T5>(object? source, string messageTemplate, T0 p0, T1 p1, T2 p2, T3 p3, T4 p4, T5 p5) => _sink?.Log(_level, _area!, source, messageTemplate, p0, p1, p2, p3, p4, p5);

        public bool Equals(ParametrizedLogger other) => ReferenceEquals(_sink, other._sink) && _level == other._level && _area == other._area;
        public override bool Equals(object? obj) => obj is ParametrizedLogger other && Equals(other);
        public override int GetHashCode() => HashCode.Combine(_sink, _level, _area);
        public override string ToString() => $"{_level}:{_area}";
        public static bool operator ==(ParametrizedLogger left, ParametrizedLogger right) => left.Equals(right);
        public static bool operator !=(ParametrizedLogger left, ParametrizedLogger right) => !left.Equals(right);
    }
}

namespace Avalonia.VisualTree
{
    public readonly partial struct TransformedBounds
    {
        public TransformedBounds(Rect bounds, Rect clip, Matrix transform)
        {
            Bounds = bounds;
            Clip = clip;
            Transform = transform;
        }

        public Rect Bounds { get; }
        public Rect Clip { get; }
        public Matrix Transform { get; }

        public bool Contains(Point point)
        {
            if (Transform.TryInvert(out var inv))
            {
                var p = point * inv;
                return Bounds.Contains(p) && Clip.Contains(point);
            }
            return false;
        }

        public bool Equals(TransformedBounds other) => Bounds.Equals(other.Bounds) && Clip.Equals(other.Clip) && Transform.Equals(other.Transform);
        public override bool Equals(object? obj) => obj is TransformedBounds other && Equals(other);
        public override int GetHashCode() => HashCode.Combine(Bounds, Clip, Transform);
        public override string ToString() => $"Bounds: {Bounds}, Clip: {Clip}, Transform: {Transform}";
        public static bool operator ==(TransformedBounds left, TransformedBounds right) => left.Equals(right);
        public static bool operator !=(TransformedBounds left, TransformedBounds right) => !left.Equals(right);
    }
}

namespace Avalonia.Utilities
{
    public static partial class AvaloniaResourcesIndexReaderWriter
    {
        private const int XmlLegacyVersion = 1;
        private const int BinaryCurrentVersion = 2;

        public static List<AvaloniaResourcesIndexEntry> ReadIndex(System.IO.Stream stream)
        {
            using var reader = new System.IO.BinaryReader(stream, System.Text.Encoding.UTF8, leaveOpen: true);
            var version = reader.ReadInt32();
            return version switch
            {
                XmlLegacyVersion => throw new NotSupportedException("Found legacy resources index format: please recompile your XAML files"),
                BinaryCurrentVersion => ReadBinaryIndex(reader),
                _ => throw new Exception($"Unknown resources index format version {version}")
            };
        }

        private static List<AvaloniaResourcesIndexEntry> ReadBinaryIndex(System.IO.BinaryReader reader)
        {
            var entryCount = reader.ReadInt32();
            var entries = new List<AvaloniaResourcesIndexEntry>(entryCount);
            for (var i = 0; i < entryCount; ++i)
            {
                entries.Add(new AvaloniaResourcesIndexEntry
                {
                    Path = reader.ReadString(),
                    Offset = reader.ReadInt32(),
                    Size = reader.ReadInt32()
                });
            }
            return entries;
        }

        public static void WriteIndex(System.IO.Stream output, List<AvaloniaResourcesIndexEntry> entries)
        {
            using var writer = new System.IO.BinaryWriter(output, System.Text.Encoding.UTF8, leaveOpen: true);
            WriteIndex(writer, entries);
        }

        private static void WriteIndex(System.IO.BinaryWriter writer, List<AvaloniaResourcesIndexEntry> entries)
        {
            writer.Write(BinaryCurrentVersion);
            writer.Write(entries.Count);
            foreach (var entry in entries)
            {
                writer.Write(entry.Path ?? string.Empty);
                writer.Write(entry.Offset);
                writer.Write(entry.Size);
            }
        }

        public static void WriteResources(System.IO.Stream output, IReadOnlyList<AvaloniaResourcesEntry> resources)
        {
            var entries = new List<AvaloniaResourcesIndexEntry>(resources.Count);
            var index = new Dictionary<string, (AvaloniaResourcesIndexEntry entry, Func<System.IO.Stream> open)>();
            var offset = 0;

            foreach (var resource in resources)
            {
                if (!string.IsNullOrEmpty(resource.SystemPath)
                    && index.TryGetValue(resource.SystemPath, out var existing))
                {
                    entries.Add(new AvaloniaResourcesIndexEntry
                    {
                        Path = resource.Path,
                        Offset = existing.entry.Offset,
                        Size = existing.entry.Size
                    });
                }
                else
                {
                    var entry = new AvaloniaResourcesIndexEntry
                    {
                        Path = resource.Path,
                        Offset = offset,
                        Size = resource.Size
                    };
                    index[resource.SystemPath ?? offset.ToString()] = (entry, resource.Open!);
                    entries.Add(entry);
                    offset += resource.Size;
                }
            }

            using var writer = new System.IO.BinaryWriter(output, System.Text.Encoding.UTF8, leaveOpen: true);
            writer.Write(0);

            var posBeforeEntries = output.Position;
            WriteIndex(writer, entries);

            var posAfterEntries = output.Position;
            var indexSize = (int)(posAfterEntries - posBeforeEntries);
            output.Position = 0L;
            writer.Write(indexSize);
            output.Position = posAfterEntries;

            foreach (var pair in index)
            {
                using var resourceStream = pair.Value.open();
                resourceStream.CopyTo(output);
            }
        }
    }
}

namespace Avalonia.Metadata
{
    public sealed partial class MarkupExtensionOptionAttribute
    {
        public MarkupExtensionOptionAttribute(object value)
        {
            Value = value;
        }

        internal MarkupExtensionOptionAttribute() { }

        public int Priority { get; set; }
        public object Value { get; } = null!;
    }
}
