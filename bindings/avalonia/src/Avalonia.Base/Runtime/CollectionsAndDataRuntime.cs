#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.ComponentModel;
using System.Globalization;
using System.Linq;
using System.Reflection;
using System.Runtime.CompilerServices;
using Avalonia.Controls;
using Avalonia.Data.Converters;
using Avalonia.LogicalTree;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Collections
{
    public partial class AvaloniaList<T>
    {
        private readonly List<T> _inner;
        private PropertyChangedEventHandler? _propertyChanged;

        public AvaloniaList() { _inner = new List<T>(); }
        public AvaloniaList(int capacity) { _inner = new List<T>(capacity); }
        public AvaloniaList(IEnumerable<T> items) { _inner = new List<T>(items ?? Array.Empty<T>()); }
        public AvaloniaList(params T[] items) { _inner = new List<T>(items ?? Array.Empty<T>()); }

        public int Count => _inner.Count;
        public int Capacity { get => _inner.Capacity; set => _inner.Capacity = value; }
        public ResetBehavior ResetBehavior { get; set; }
        public Action<T>? Validate { get; set; }

        public event NotifyCollectionChangedEventHandler? CollectionChanged;
        public event PropertyChangedEventHandler? PropertyChanged
        {
            add => _propertyChanged += value;
            remove => _propertyChanged -= value;
        }

        public T this[int index]
        {
            get => _inner[index];
            set
            {
                Validate?.Invoke(value);
                var old = _inner[index];
                _inner[index] = value;
                CollectionChanged?.Invoke(this, new NotifyCollectionChangedEventArgs(NotifyCollectionChangedAction.Replace, value, old, index));
                _propertyChanged?.Invoke(this, new PropertyChangedEventArgs("Item[]"));
            }
        }

        public virtual void Add(T item)
        {
            Validate?.Invoke(item);
            int idx = _inner.Count;
            _inner.Add(item);
            CollectionChanged?.Invoke(this, new NotifyCollectionChangedEventArgs(NotifyCollectionChangedAction.Add, item, idx));
            OnCountChanged();
        }

        public virtual void AddRange(IEnumerable<T> items) => InsertRange(_inner.Count, items);

        public virtual void Clear()
        {
            if (_inner.Count == 0) return;
            var old = ResetBehavior == ResetBehavior.Remove ? _inner.ToArray() : null;
            _inner.Clear();
            if (old != null)
                CollectionChanged?.Invoke(this, new NotifyCollectionChangedEventArgs(NotifyCollectionChangedAction.Remove, (IList)old, 0));
            else
                CollectionChanged?.Invoke(this, new NotifyCollectionChangedEventArgs(NotifyCollectionChangedAction.Reset));
            OnCountChanged();
        }

        public bool Contains(T item) => _inner.Contains(item);
        public void CopyTo(T[] array, int arrayIndex) => _inner.CopyTo(array, arrayIndex);
        public int IndexOf(T item) => _inner.IndexOf(item);
        public IEnumerable<T> GetRange(int index, int count) => _inner.GetRange(index, count);

        public void EnsureCapacity(int capacity)
        {
            var currentCapacity = _inner.Capacity;
            if (currentCapacity < capacity)
            {
                var newCapacity = currentCapacity == 0 ? 4 : currentCapacity * 2;
                if (newCapacity < capacity) newCapacity = capacity;
                _inner.Capacity = newCapacity;
            }
        }

        public virtual void Insert(int index, T item)
        {
            Validate?.Invoke(item);
            _inner.Insert(index, item);
            CollectionChanged?.Invoke(this, new NotifyCollectionChangedEventArgs(NotifyCollectionChangedAction.Add, item, index));
            OnCountChanged();
        }

        public virtual void InsertRange(int index, IEnumerable<T> items)
        {
            if (items is null) throw new ArgumentNullException(nameof(items));
            var added = items.ToList();
            if (added.Count == 0)
            {
                if ((uint)index > (uint)_inner.Count) throw new ArgumentOutOfRangeException(nameof(index));
                return;
            }
            foreach (var it in added) Validate?.Invoke(it);
            _inner.InsertRange(index, added);
            CollectionChanged?.Invoke(this, new NotifyCollectionChangedEventArgs(NotifyCollectionChangedAction.Add, (IList)added, index));
            OnCountChanged();
        }

        public void Move(int oldIndex, int newIndex)
        {
            var item = _inner[oldIndex];
            _inner.RemoveAt(oldIndex);
            _inner.Insert(newIndex, item);
            CollectionChanged?.Invoke(this, new NotifyCollectionChangedEventArgs(NotifyCollectionChangedAction.Move, item, newIndex, oldIndex));
        }

        public void MoveRange(int oldIndex, int count, int newIndex)
        {
            var items = _inner.GetRange(oldIndex, count);
            var modifiedNewIndex = newIndex;
            _inner.RemoveRange(oldIndex, count);
            if (newIndex > oldIndex)
                modifiedNewIndex -= count - 1;
            _inner.InsertRange(modifiedNewIndex, items);
            CollectionChanged?.Invoke(this, new NotifyCollectionChangedEventArgs(NotifyCollectionChangedAction.Move, (IList)items, newIndex, oldIndex));
        }

        public virtual bool Remove(T item)
        {
            int idx = _inner.IndexOf(item);
            if (idx < 0) return false;
            RemoveAt(idx);
            return true;
        }

        public virtual void RemoveAll(IEnumerable<T> items)
        {
            if (items is null) throw new ArgumentNullException(nameof(items));
            var hItems = new HashSet<T>(items);
            int counter = 0;
            for (int i = _inner.Count - 1; i >= 0; --i)
            {
                if (hItems.Contains(_inner[i]))
                {
                    counter += 1;
                }
                else if (counter > 0)
                {
                    RemoveRange(i + 1, counter);
                    counter = 0;
                }
            }
            if (counter > 0)
                RemoveRange(0, counter);
        }

        public virtual void RemoveAt(int index)
        {
            var item = _inner[index];
            _inner.RemoveAt(index);
            CollectionChanged?.Invoke(this, new NotifyCollectionChangedEventArgs(NotifyCollectionChangedAction.Remove, item, index));
            OnCountChanged();
        }

        public virtual void RemoveRange(int index, int count)
        {
            if (count <= 0) return;
            var removed = _inner.GetRange(index, count);
            _inner.RemoveRange(index, count);
            CollectionChanged?.Invoke(this, new NotifyCollectionChangedEventArgs(NotifyCollectionChangedAction.Remove, (IList)removed, index));
            OnCountChanged();
        }

        public Enumerator GetEnumerator() => new(_inner);
        IEnumerator<T> IEnumerable<T>.GetEnumerator() => _inner.GetEnumerator();
        IEnumerator IEnumerable.GetEnumerator() => _inner.GetEnumerator();

        public partial struct Enumerator
        {
            private readonly List<T>? _inner;
            private int _index;
            private T _current;

            public Enumerator(List<T> inner)
            {
                _inner = inner;
                _index = -1;
                _current = default!;
            }

            public T Current => _current;
            object? IEnumerator.Current => _current;

            public bool MoveNext()
            {
                if (_inner == null || ++_index >= _inner.Count)
                {
                    _current = default!;
                    return false;
                }
                _current = _inner[_index];
                return true;
            }

            void IEnumerator.Reset() { _index = -1; _current = default!; }
            public void Dispose() { }
        }
        bool ICollection<T>.IsReadOnly => false;
        bool IList.IsFixedSize => false;
        bool IList.IsReadOnly => false;
        bool ICollection.IsSynchronized => false;
        object ICollection.SyncRoot => ((ICollection)_inner).SyncRoot;
        object? IList.this[int index] { get => this[index]; set => this[index] = (T)value!; }
        int IList.Add(object? value) { Add((T)value!); return _inner.Count - 1; }
        bool IList.Contains(object? value) => value is T t && Contains(t);
        int IList.IndexOf(object? value) => value is T t ? IndexOf(t) : -1;
        void IList.Insert(int index, object? value) => Insert(index, (T)value!);
        void IList.Remove(object? value) { if (value is T t) Remove(t); }
        void ICollection.CopyTo(Array array, int index) => ((ICollection)_inner).CopyTo(array, index);

        private void OnCountChanged()
        {
            _propertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Count)));
        }
    }

    public static partial class AvaloniaListExtensions
    {
        public static IDisposable ForEachItem<T>(
            this IAvaloniaReadOnlyList<T> collection,
            Action<T> added,
            Action<T> removed,
            Action reset,
            bool weakSubscription = false)
            => ForEachItem(collection, (_, item) => added(item), (_, item) => removed(item), reset, weakSubscription);

        public static IDisposable ForEachItem<T>(
            this IAvaloniaReadOnlyList<T> collection,
            Action<int, T> added,
            Action<int, T> removed,
            Action reset,
            bool weakSubscription = false)
        {
            for (int i = 0; i < collection.Count; i++)
                added(i, collection[i]);

            void Handler(object? sender, NotifyCollectionChangedEventArgs e)
            {
                switch (e.Action)
                {
                    case NotifyCollectionChangedAction.Add:
                        if (e.NewItems != null)
                        {
                            int idx = e.NewStartingIndex;
                            foreach (T item in e.NewItems)
                                added(idx++, item);
                        }
                        break;
                    case NotifyCollectionChangedAction.Remove:
                        if (e.OldItems != null)
                        {
                            int idx = e.OldStartingIndex;
                            foreach (T item in e.OldItems)
                                removed(idx++, item);
                        }
                        break;
                    case NotifyCollectionChangedAction.Replace:
                        if (e.OldItems != null)
                        {
                            int idx = e.OldStartingIndex;
                            foreach (T item in e.OldItems)
                                removed(idx++, item);
                        }
                        if (e.NewItems != null)
                        {
                            int idx = e.NewStartingIndex;
                            foreach (T item in e.NewItems)
                                added(idx++, item);
                        }
                        break;
                    case NotifyCollectionChangedAction.Move:
                        if (e.OldItems != null)
                        {
                            int idx = e.OldStartingIndex;
                            foreach (T item in e.OldItems)
                                removed(idx++, item);
                        }
                        if (e.NewItems != null)
                        {
                            int idx = e.NewStartingIndex;
                            foreach (T item in e.NewItems)
                                added(idx++, item);
                        }
                        break;
                    case NotifyCollectionChangedAction.Reset:
                        reset();
                        for (int i = 0; i < collection.Count; i++)
                            added(i, collection[i]);
                        break;
                }
            }

            collection.CollectionChanged += Handler;
            return new CallbackDisposable(() => collection.CollectionChanged -= Handler);
        }

        public static IDisposable TrackItemPropertyChanged<T>(
            this IAvaloniaReadOnlyList<T> collection,
            Action<Tuple<object, PropertyChangedEventArgs>> callback)
        {
            var tracked = new List<INotifyPropertyChanged>();
            void OnProp(object? s, PropertyChangedEventArgs e)
            {
                if (s != null) callback(Tuple.Create(s, e));
            }
            void Track(T item)
            {
                if (item is INotifyPropertyChanged npc)
                {
                    npc.PropertyChanged += OnProp;
                    tracked.Add(npc);
                }
            }
            void Untrack(T item)
            {
                if (item is INotifyPropertyChanged npc)
                {
                    npc.PropertyChanged -= OnProp;
                    tracked.Remove(npc);
                }
            }
            void ClearAll()
            {
                foreach (var npc in tracked) npc.PropertyChanged -= OnProp;
                tracked.Clear();
            }
            var sub = collection.ForEachItem(Track, Untrack, ClearAll);
            return new CallbackDisposable(() => { sub.Dispose(); ClearAll(); });
        }

        private sealed class CallbackDisposable(Action onDispose) : IDisposable
        {
            private Action? _onDispose = onDispose;
            public void Dispose() => System.Threading.Interlocked.Exchange(ref _onDispose, null)?.Invoke();
        }
    }
}

namespace Avalonia.Controls
{
    public partial class Classes
    {
        internal StyledElement? Owner { get; set; }

        public Classes() { }
        public Classes(IEnumerable<string> items) : base(items) { }
        public Classes(params string[] items) : base(items) { }

        public override void Add(string name)
        {
            if (string.IsNullOrEmpty(name) || Contains(name)) return;
            base.Add(name);
            SyncNative(name, add: true);
        }

        public override void AddRange(IEnumerable<string> names)
        {
            foreach (var n in names) Add(n);
        }

        public override bool Remove(string name)
        {
            var removed = base.Remove(name);
            if (removed) SyncNative(name, add: false);
            return removed;
        }

        public override void Clear()
        {
            var existing = this.ToList();
            base.Clear();
            foreach (var name in existing) SyncNative(name, add: false);
        }

        public static Classes Parse(string s)
        {
            if (string.IsNullOrWhiteSpace(s)) return new Classes();
            return new Classes(s.Split(new[] { ' ' }, StringSplitOptions.RemoveEmptyEntries));
        }

        public void Replace(IList<string> source)
        {
            if (source is null) throw new ArgumentNullException(nameof(source));
            var toRemove = new List<string>();
            for (int i = 0; i < Count; i++)
            {
                var c = this[i];
                if (!c.StartsWith(':') && !source.Contains(c))
                    toRemove.Add(c);
            }
            foreach (var r in toRemove) Remove(r);
            foreach (var a in source) Add(a);
        }

        public void Set(string name, bool value)
        {
            if (value) Add(name);
            else Remove(name);
        }

        void IPseudoClasses.Add(string name) => Add(name);
        bool IPseudoClasses.Remove(string name) => Remove(name);

        private void SyncNative(string name, bool add)
        {
            var h = Owner?.FerroHandle ?? 0;
            if (h == 0 || !FerroNative.IsAvailable) return;
            var ring = FerroSharedRing.GetOrInit();
            bool isPseudo = name.StartsWith(':');
            if (ring.IsBatching)
            {
                if (isPseudo) ring.EnqueuePseudoClass(h, name, add);
                else ring.EnqueueStyleClass(h, name, add);
            }
            else
            {
                if (isPseudo) FerroNative.SetPseudoClass(h, name, add);
                else if (add) FerroNative.StyleClassAdd(h, name);
                else FerroNative.StyleClassRemove(h, name);
            }
        }
    }
}

namespace Avalonia.Data
{
    public static partial class BindingOperations
    {
        public static readonly object DoNothing = new DoNothingMarker();
        private sealed class DoNothingMarker { public override string ToString() => "(do nothing)"; }
    }

    public partial class RelativeSource
    {
        public RelativeSource() { Mode = RelativeSourceMode.FindAncestor; AncestorLevel = 1; }
        public RelativeSource(RelativeSourceMode mode) { Mode = mode; AncestorLevel = 1; }
        public RelativeSourceMode Mode { get; set; }
        public Type? AncestorType { get; set; }
        public int AncestorLevel { get; set; } = 1;
    }

    public abstract partial class BindingBase
    {
        internal virtual BindingExpressionBase CreateExpression(
            AvaloniaObject target,
            AvaloniaProperty targetProperty,
            BindingPriority? priorityOverride = null,
            Action<object?>? valueSink = null)
            => new FerroBindingExpression(target, targetProperty, this, priorityOverride, valueSink);
    }

    internal sealed class ObservableBinding<T>(IObservable<T> source) : BindingBase
    {
        internal override BindingExpressionBase CreateExpression(
            AvaloniaObject target,
            AvaloniaProperty targetProperty,
            BindingPriority? priorityOverride = null,
            Action<object?>? valueSink = null)
            => new ObservableBindingExpression<T>(target, targetProperty, source, priorityOverride ?? BindingPriority.LocalValue, valueSink);
    }

    internal sealed class ObservableBindingExpression<T> : BindingExpressionBase
    {
        private readonly AvaloniaObject _target;
        private readonly Action<object?>? _valueSink;
        private IDisposable? _sub;
        private bool _disposed;

        public ObservableBindingExpression(
            AvaloniaObject target,
            AvaloniaProperty targetProperty,
            IObservable<T> source,
            BindingPriority priority,
            Action<object?>? valueSink)
        {
            _target = target;
            _targetProperty = targetProperty;
            _priority = priority;
            _valueSink = valueSink;
            _sub = source.Subscribe(new Obs(this));
        }

        private void OnNext(T value)
        {
            if (_disposed || _targetProperty == null) return;
            object? boxed = value;
            if (ReferenceEquals(boxed, BindingOperations.DoNothing)) return;
            if (_valueSink != null)
                _valueSink(boxed);
            else
                _target.ApplyUntypedBindingValueInternal(_targetProperty, boxed, _priority);
        }

        public override void Dispose()
        {
            if (_disposed) return;
            _disposed = true;
            _sub?.Dispose();
            _sub = null;
        }

        private sealed class Obs(ObservableBindingExpression<T> owner) : IObserver<T>
        {
            private readonly WeakReference<ObservableBindingExpression<T>> _weak = new(owner);
            public void OnCompleted() { }
            public void OnError(Exception error) { }
            public void OnNext(T value)
            {
                if (_weak.TryGetTarget(out var expr))
                    expr.OnNext(value);
            }
        }
    }

    public partial class BindingChainException
    {
        private readonly string? _message;

        public BindingChainException() { }
        public BindingChainException(string message) : base(message) { _message = message; }

        public BindingChainException(string message, string expression, string errorPoint) : base(message)
        {
            _message = message;
            Expression = expression;
            ExpressionErrorPoint = errorPoint;
        }

        public string Expression { get; protected set; } = string.Empty;
        public string ExpressionErrorPoint { get; protected set; } = string.Empty;
        public override string Message => _message ?? base.Message;
    }

    public partial class BindingNotification
    {
        public static readonly BindingNotification Null = new((object?)null);
        public static readonly BindingNotification UnsetValue = new(AvaloniaProperty.UnsetValue);

        private object? _value = AvaloniaProperty.UnsetValue;

        public BindingNotification(object? value)
        {
            _value = value;
            ErrorType = BindingErrorType.None;
        }

        public BindingNotification(Exception error, BindingErrorType errorType)
        {
            Error = error ?? throw new ArgumentNullException(nameof(error));
            ErrorType = errorType;
            _value = AvaloniaProperty.UnsetValue;
        }

        public BindingNotification(Exception error, BindingErrorType errorType, object? fallbackValue)
        {
            Error = error ?? throw new ArgumentNullException(nameof(error));
            ErrorType = errorType;
            _value = fallbackValue;
        }

        protected internal BindingNotification() { }

        public Exception? Error { get; set; }
        public BindingErrorType ErrorType { get; set; }
        public bool HasValue => !ReferenceEquals(_value, AvaloniaProperty.UnsetValue);
        public object? Value => _value;

        public void AddError(Exception e, BindingErrorType type)
        {
            if (e is null) throw new ArgumentNullException(nameof(e));
            Error = Error is null ? e : new AggregateException(Error, e);
            if (type != BindingErrorType.None)
                ErrorType = type;
        }

        public void ClearValue() => _value = AvaloniaProperty.UnsetValue;
        public void SetValue(object? value) => _value = value;

        public static object? ExtractValue(object? o) => o is BindingNotification bn ? bn.Value : o;
        public static object? ExtractError(object? o) => o is BindingNotification bn ? bn.Error : null;

        public bool Equals(BindingNotification? other)
        {
            if (other is null) return false;
            if (ReferenceEquals(this, other)) return true;
            return Equals(_value, other._value) && ErrorType == other.ErrorType && Equals(Error, other.Error);
        }

        public override bool Equals(object? obj) => Equals(obj as BindingNotification);
        public override int GetHashCode() => HashCode.Combine(_value, ErrorType, Error);
        public override string ToString() => ErrorType == BindingErrorType.None ? $"{{{_value}}}" : $"{{{ErrorType}: {Error?.Message}}}";

        public static object? UpdateValue(object? o, object? value)
        {
            if (o is BindingNotification bn)
            {
                bn.SetValue(value);
                return bn;
            }
            return value;
        }

        public static bool operator ==(BindingNotification? a, BindingNotification? b)
            => ReferenceEquals(a, b) || (a is not null && a.Equals(b));

        public static bool operator !=(BindingNotification? a, BindingNotification? b) => !(a == b);
    }

    public partial class ReflectionBinding
    {
        public ReflectionBinding() { }
        public ReflectionBinding(string path) { Path = path; }
        public ReflectionBinding(string path, BindingMode mode) { Path = path; Mode = mode; }
        public string Path { get; set; } = string.Empty;
        public string? ElementName { get; set; }
        public RelativeSource? RelativeSource { get; set; }
        public object? Source { get; set; }
        public IValueConverter? Converter { get; set; }
        public object? ConverterParameter { get; set; }
        public string? StringFormat { get; set; }
        public object? FallbackValue { get; set; } = AvaloniaProperty.UnsetValue;
        public object? TargetNullValue { get; set; } = AvaloniaProperty.UnsetValue;
        public BindingMode Mode { get; set; }
        public BindingPriority Priority { get; set; }

        internal StyledElement? AnchorTarget { get; set; }
        internal Controls.INameScope? AnchorNameScope { get; set; }
        internal Func<string, Type?>? XamlTypeResolver { get; set; }
        internal bool IsCompiledMode { get; set; }
    }

    public partial class TemplateBinding
    {
        public TemplateBinding() { }
        public TemplateBinding(AvaloniaProperty property) { Property = property; }
        public AvaloniaProperty? Property { get; set; }
        public IValueConverter? Converter { get; set; }
        public object? ConverterParameter { get; set; }
        public string? StringFormat { get; set; }
        public BindingMode Mode { get; set; }
        public BindingBase ProvideValue() => this;
    }

    public static partial class BindingOperations
    {
        public static BindingExpressionBase? GetBindingExpressionBase(AvaloniaObject target, AvaloniaProperty property)
        {
            if (target is null) throw new ArgumentNullException(nameof(target));
            if (property is null) throw new ArgumentNullException(nameof(property));
            return target.GetBindingExpressionBaseInternal(property);
        }
    }

    public partial class CompiledBindingPath
    {
        private readonly string _path;
        internal object? SourceOverride { get; }
        internal RelativeSource? RelativeSourceOverride { get; }
        internal string? ElementNameOverride { get; }

        public CompiledBindingPath() : this(string.Empty) { }

        internal CompiledBindingPath(string path, object? sourceOverride = null, RelativeSource? relativeSource = null, string? elementName = null)
        {
            _path = path ?? string.Empty;
            SourceOverride = sourceOverride;
            RelativeSourceOverride = relativeSource;
            ElementNameOverride = elementName;
        }

        public override string ToString() => _path;
    }

    public partial class CompiledBindingPathBuilder
    {
        private readonly List<string> _segments = new();
        private RelativeSource? _relativeSource;
        private string? _elementName;

        public CompiledBindingPathBuilder() { }

        public CompiledBindingPathBuilder Property(Core.IPropertyInfo info, Func<WeakReference<object>, Core.IPropertyInfo, Core.Plugins.IPropertyAccessor> accessorFactory)
            => Property(info, accessorFactory, acceptsNull: false);

        public CompiledBindingPathBuilder Property(Core.IPropertyInfo info, Func<WeakReference<object>, Core.IPropertyInfo, Core.Plugins.IPropertyAccessor> accessorFactory, bool acceptsNull)
        {
            if (info != null && !string.IsNullOrEmpty(info.Name))
                _segments.Add(_segments.Count > 0 ? "." + info.Name : info.Name);
            return this;
        }

        public CompiledBindingPathBuilder Property<TSource, TResult>(Core.IPropertyInfo<TSource, TResult> info, Func<WeakReference<object>, Core.IPropertyInfo, Core.Plugins.IPropertyAccessor> accessorFactory, bool acceptsNull) where TSource : class
            => Property((Core.IPropertyInfo)info, accessorFactory, acceptsNull);

        public CompiledBindingPathBuilder ArrayElement(int[] indices, Type elementType)
        {
            if (indices != null && indices.Length > 0)
                _segments.Add("[" + string.Join(",", indices) + "]");
            return this;
        }

        public CompiledBindingPathBuilder Ancestor(Type ancestorType, int level)
        {
            _relativeSource = new RelativeSource(RelativeSourceMode.FindAncestor) { AncestorType = ancestorType, AncestorLevel = level };
            return this;
        }

        public CompiledBindingPathBuilder Self()
        {
            _relativeSource = new RelativeSource(RelativeSourceMode.Self);
            return this;
        }

        public CompiledBindingPathBuilder TemplatedParent()
        {
            _relativeSource = new RelativeSource(RelativeSourceMode.TemplatedParent);
            return this;
        }

        public CompiledBindingPathBuilder ElementName(Controls.INameScope nameScope, string name)
        {
            _elementName = name;
            return this;
        }

        public CompiledBindingPathBuilder Not()
        {
            _segments.Insert(0, "!");
            return this;
        }

        public CompiledBindingPathBuilder StreamObservable<T>() { _segments.Add("^"); return this; }
        public CompiledBindingPathBuilder StreamObservable() { _segments.Add("^"); return this; }
        public CompiledBindingPathBuilder StreamTask<T>() { _segments.Add("^"); return this; }
        public CompiledBindingPathBuilder StreamTask() { _segments.Add("^"); return this; }
        public CompiledBindingPathBuilder Method(RuntimeMethodHandle handle, RuntimeTypeHandle delegateType) => this;
        public CompiledBindingPathBuilder Method(RuntimeMethodHandle handle, RuntimeTypeHandle delegateType, bool acceptsNull) => this;
        public CompiledBindingPathBuilder Command(string methodName, Action<object, object> executeHelper, Func<object, object, bool> canExecuteHelper, string[] dependsOnProperties)
        {
            if (!string.IsNullOrEmpty(methodName))
                _segments.Add(_segments.Count > 0 ? "." + methodName : methodName);
            return this;
        }

        public CompiledBindingPathBuilder TypeCast<T>() => this;
        public CompiledBindingPathBuilder TypeCast(Type targetType) => this;
        public CompiledBindingPathBuilder VisualAncestor(Type ancestorType, int level)
        {
            _relativeSource = new RelativeSource(RelativeSourceMode.FindAncestor) { AncestorType = ancestorType, AncestorLevel = level };
            return this;
        }

        public CompiledBindingPath Build()
            => new CompiledBindingPath(string.Concat(_segments), null, _relativeSource, _elementName);
    }

    public partial class CompiledBinding
    {
        public CompiledBinding() { }
        public CompiledBinding(CompiledBindingPath path) { Path = path; }

        public CompiledBindingPath Path { get; set; } = new CompiledBindingPath();
        public object? Source { get; set; } = AvaloniaProperty.UnsetValue;
        public IValueConverter? Converter { get; set; }
        public CultureInfo? ConverterCulture { get; set; }
        public object? ConverterParameter { get; set; }
        public int Delay { get; set; }
        public object? FallbackValue { get; set; } = AvaloniaProperty.UnsetValue;
        public BindingMode Mode { get; set; }
        public BindingPriority Priority { get; set; }
        public string? StringFormat { get; set; }
        public object? TargetNullValue { get; set; } = AvaloniaProperty.UnsetValue;
        public UpdateSourceTrigger UpdateSourceTrigger { get; set; }

        internal StyledElement? AnchorTarget { get; set; }
        internal Controls.INameScope? AnchorNameScope { get; set; }
        internal Func<string, Type?>? XamlTypeResolver { get; set; }

        public static CompiledBinding Create<TIn, TOut>(
            System.Linq.Expressions.Expression<Func<TIn, TOut>> expression,
            object? source = null,
            IValueConverter? converter = null,
            BindingMode mode = BindingMode.Default,
            BindingPriority priority = BindingPriority.LocalValue,
            CultureInfo? converterCulture = null,
            object? converterParameter = null,
            object? fallbackValue = null,
            string? stringFormat = null,
            object? targetNullValue = null,
            UpdateSourceTrigger updateSourceTrigger = UpdateSourceTrigger.Default,
            int delay = 0)
        {
            if (expression is null) throw new ArgumentNullException(nameof(expression));
            var pathStr = ExtractExpressionPath(expression.Body);
            return new CompiledBinding(new CompiledBindingPath(pathStr))
            {
                Source = source ?? AvaloniaProperty.UnsetValue,
                Converter = converter,
                Mode = mode,
                Priority = priority,
                ConverterCulture = converterCulture,
                ConverterParameter = converterParameter,
                FallbackValue = fallbackValue ?? AvaloniaProperty.UnsetValue,
                StringFormat = stringFormat,
                TargetNullValue = targetNullValue ?? AvaloniaProperty.UnsetValue,
                UpdateSourceTrigger = updateSourceTrigger,
                Delay = delay,
            };
        }

        private static string ExtractExpressionPath(System.Linq.Expressions.Expression expr)
        {
            var parts = new List<string>();
            System.Linq.Expressions.Expression? cur = expr;
            while (cur != null)
            {
                switch (cur)
                {
                    case System.Linq.Expressions.UnaryExpression ue when ue.NodeType is System.Linq.Expressions.ExpressionType.Convert or System.Linq.Expressions.ExpressionType.ConvertChecked or System.Linq.Expressions.ExpressionType.TypeAs:
                        cur = ue.Operand;
                        break;
                    case System.Linq.Expressions.MemberExpression me:
                        parts.Add("." + me.Member.Name);
                        cur = me.Expression;
                        break;
                    case System.Linq.Expressions.BinaryExpression be when be.NodeType == System.Linq.Expressions.ExpressionType.ArrayIndex:
                        var idxVal = EvaluateExpressionConstant(be.Right);
                        parts.Add($"[{idxVal}]");
                        cur = be.Left;
                        break;
                    case System.Linq.Expressions.IndexExpression ie:
                        var idxArgs = string.Join(",", ie.Arguments.Select(EvaluateExpressionConstant));
                        parts.Add($"[{idxArgs}]");
                        cur = ie.Object;
                        break;
                    case System.Linq.Expressions.MethodCallExpression mce when mce.Method.Name == "get_Item" && mce.Object != null:
                        var mArgs = string.Join(",", mce.Arguments.Select(EvaluateExpressionConstant));
                        parts.Add($"[{mArgs}]");
                        cur = mce.Object;
                        break;
                    case System.Linq.Expressions.ParameterExpression:
                        cur = null;
                        break;
                    default:
                        cur = null;
                        break;
                }
            }
            parts.Reverse();
            var result = string.Concat(parts);
            if (result.StartsWith('.'))
                result = result.Substring(1);
            return result;
        }

        private static object? EvaluateExpressionConstant(System.Linq.Expressions.Expression expr)
        {
            if (expr is System.Linq.Expressions.ConstantExpression ce) return ce.Value;
            return System.Linq.Expressions.Expression.Lambda(expr).Compile().DynamicInvoke();
        }
    }

    public partial class MultiBinding
    {
        public IList<BindingBase> Bindings { get; set; } = new List<BindingBase>();
        public IMultiValueConverter? Converter { get; set; }
        public object? ConverterParameter { get; set; }
        public string? StringFormat { get; set; }
        public object? FallbackValue { get; set; } = AvaloniaProperty.UnsetValue;
        public object? TargetNullValue { get; set; } = AvaloniaProperty.UnsetValue;
        public BindingMode Mode { get; set; }
        public BindingPriority Priority { get; set; }

        internal override BindingExpressionBase CreateExpression(
            AvaloniaObject target,
            AvaloniaProperty targetProperty,
            BindingPriority? priorityOverride = null,
            Action<object?>? valueSink = null)
            => new FerroMultiBindingExpression(target, targetProperty, this, priorityOverride, valueSink);
    }

    public abstract partial class BindingExpressionBase
    {
        internal AvaloniaProperty? _targetProperty;
        internal BindingPriority _priority;
        public AvaloniaProperty TargetProperty => _targetProperty!;
        public BindingPriority Priority => _priority;
        public virtual void Dispose() { }
        public virtual void UpdateSource() { }
        public virtual void UpdateTarget() { }
    }

    internal sealed class FerroBindingExpression : BindingExpressionBase
    {
        private readonly AvaloniaObject _target;
        private readonly StyledElement? _anchor;
        private readonly Controls.INameScope? _anchorScope;
        private readonly Func<string, Type?>? _typeResolver;
        private readonly string _originalPath;
        private readonly string _path;
        private readonly int _negateCount;
        private readonly bool _isCompiled;
        private readonly object? _explicitSource;
        private readonly string? _elementName;
        private readonly RelativeSource? _relativeSource;
        private readonly AvaloniaProperty? _templateProp;
        private readonly IValueConverter? _converter;
        private readonly object? _converterParam;
        private readonly CultureInfo? _converterCulture;
        private readonly string? _stringFormat;
        private readonly object? _fallbackValue;
        private readonly object? _targetNullValue;
        private readonly BindingMode _mode;
        private readonly Action<object?>? _valueSink;
        private sealed class StreamEntry
        {
            public IDisposable? Subscription;
            public bool HasValue;
            public object? LatestValue;
            public bool TaskHooked;
        }

        private sealed class WeakSourceProxy(FerroBindingExpression owner)
        {
            private readonly WeakReference<FerroBindingExpression> _weak = new(owner);

            public void OnInpcChanged(object? sender, PropertyChangedEventArgs e)
            {
                if (_weak.TryGetTarget(out var expr))
                    expr.OnSourcePropertyChanged(sender, e);
                else if (sender is INotifyPropertyChanged inpc)
                    inpc.PropertyChanged -= OnInpcChanged;
            }

            public void OnAoChanged(object? sender, AvaloniaPropertyChangedEventArgs e)
            {
                if (_weak.TryGetTarget(out var expr))
                    expr.OnSourceAoPropertyChanged(sender, e);
                else if (sender is AvaloniaObject ao)
                    ao.PropertyChanged -= OnAoChanged;
            }

            public void OnStreamValue(StreamEntry entry, object? val)
            {
                entry.LatestValue = val;
                entry.HasValue = true;
                if (_weak.TryGetTarget(out var expr))
                {
                    if (!expr._disposed && !expr._inStreamSubscribe)
                        expr.UpdateTarget();
                }
                else
                {
                    entry.Subscription?.Dispose();
                    entry.Subscription = null;
                }
            }

            public void OnTaskCompleted()
            {
                if (_weak.TryGetTarget(out var expr) && !expr._disposed)
                    expr.UpdateTarget();
            }
        }

        private readonly WeakSourceProxy _weakProxy;
        private readonly List<INotifyPropertyChanged> _subscribedInpcs = new();
        private readonly List<AvaloniaObject> _subscribedAos = new();
        private readonly Dictionary<object, StreamEntry> _streamCache = new(ReferenceEqualityComparer.Instance);
        private StyledElement? _parentObserved;
        private bool _updating;
        private bool _inStreamSubscribe;
        private bool _disposed;
        private bool _oneTimeApplied;

        public FerroBindingExpression(
            AvaloniaObject target,
            AvaloniaProperty targetProperty,
            BindingBase binding,
            BindingPriority? priorityOverride = null,
            Action<object?>? valueSink = null)
        {
            _weakProxy = new WeakSourceProxy(this);
            _target = target;
            _targetProperty = targetProperty;
            _valueSink = valueSink;

            string rawPath = string.Empty;
            string? elemName = null;
            RelativeSource? relSrc = null;

            switch (binding)
            {
                case ReflectionBinding rb:
                    rawPath = rb.Path ?? string.Empty;
                    _explicitSource = ReferenceEquals(rb.Source, AvaloniaProperty.UnsetValue) ? null : rb.Source;
                    elemName = rb.ElementName;
                    relSrc = rb.RelativeSource;
                    _converter = rb.Converter;
                    _converterParam = rb.ConverterParameter;
                    _converterCulture = rb.ConverterCulture;
                    _stringFormat = rb.StringFormat;
                    _fallbackValue = rb.FallbackValue;
                    _targetNullValue = rb.TargetNullValue;
                    _mode = ResolveMode(rb.Mode, targetProperty);
                    _priority = priorityOverride ?? rb.Priority;
                    _anchor = rb.AnchorTarget;
                    _anchorScope = rb.AnchorNameScope;
                    _typeResolver = rb.XamlTypeResolver ?? (rb.TypeResolver is { } pubTr
                        ? name =>
                        {
                            int colon = name.IndexOf(':');
                            return colon > 0 ? pubTr(name[..colon], name[(colon + 1)..]) : pubTr(string.Empty, name);
                        }
                        : null);
                    _isCompiled = rb.IsCompiledMode;
                    break;
                case CompiledBinding cb:
                    rawPath = cb.Path?.ToString() ?? string.Empty;
                    _explicitSource = ReferenceEquals(cb.Source, AvaloniaProperty.UnsetValue) ? cb.Path?.SourceOverride : cb.Source;
                    elemName = cb.Path?.ElementNameOverride;
                    relSrc = cb.Path?.RelativeSourceOverride;
                    _converter = cb.Converter;
                    _converterParam = cb.ConverterParameter;
                    _converterCulture = cb.ConverterCulture;
                    _stringFormat = cb.StringFormat;
                    _fallbackValue = cb.FallbackValue;
                    _targetNullValue = cb.TargetNullValue;
                    _mode = ResolveMode(cb.Mode, targetProperty);
                    _priority = priorityOverride ?? cb.Priority;
                    _anchor = cb.AnchorTarget;
                    _anchorScope = cb.AnchorNameScope;
                    _typeResolver = cb.XamlTypeResolver;
                    _isCompiled = true;
                    break;
                case TemplateBinding tb:
                    _templateProp = tb.Property;
                    rawPath = tb.Property?.Name ?? string.Empty;
                    relSrc = new RelativeSource(RelativeSourceMode.TemplatedParent);
                    _converter = tb.Converter;
                    _converterParam = tb.ConverterParameter;
                    _converterCulture = tb.ConverterCulture;
                    _stringFormat = tb.StringFormat;
                    _fallbackValue = AvaloniaProperty.UnsetValue;
                    _targetNullValue = AvaloniaProperty.UnsetValue;
                    _mode = tb.Mode == BindingMode.Default ? BindingMode.OneWay : tb.Mode;
                    _priority = priorityOverride ?? BindingPriority.Template;
                    break;
                default:
                    _fallbackValue = AvaloniaProperty.UnsetValue;
                    _targetNullValue = AvaloniaProperty.UnsetValue;
                    _mode = BindingMode.OneWay;
                    _priority = priorityOverride ?? BindingPriority.LocalValue;
                    break;
            }

            _originalPath = rawPath.Trim();
            ParseLeadingPrefixes(_originalPath, _typeResolver, ref elemName, ref relSrc, out _path, out _negateCount);
            _elementName = elemName;
            _relativeSource = relSrc;

            var hostSe = _target as StyledElement ?? _anchor;
            if (hostSe != null)
            {
                if (_targetProperty == StyledElement.DataContextProperty && ReferenceEquals(hostSe, _target))
                {
                    hostSe.AttachedToLogicalTree += OnTreeChanged;
                    hostSe.DetachedFromLogicalTree += OnTreeChanged;
                    AttachParentDataContextObserver(hostSe);
                }
                else
                {
                    hostSe.DataContextChanged += OnDataContextOrTreeChanged;
                    hostSe.AttachedToLogicalTree += OnTreeChanged;
                    hostSe.DetachedFromLogicalTree += OnTreeChanged;
                }
                if (_templateProp != null || _relativeSource?.Mode == RelativeSourceMode.TemplatedParent)
                    hostSe.PropertyChanged += OnHostTemplatedParentChanged;
            }
            if ((_target as Visual ?? _anchor as Visual) is Visual vis)
            {
                vis.AttachedToVisualTree += OnVisualTreeChanged;
                vis.DetachedFromVisualTree += OnVisualTreeChanged;
            }
            if (_mode == BindingMode.TwoWay || _mode == BindingMode.OneWayToSource)
                _target.PropertyChanged += OnTargetPropertyChanged;

            ResolveAndUpdate();
        }

        private void OnHostTemplatedParentChanged(object? sender, AvaloniaPropertyChangedEventArgs e)
        {
            if (!_disposed && e.Property == StyledElement.TemplatedParentProperty)
                ResolveAndUpdate();
        }

        private static void ParseLeadingPrefixes(
            string raw,
            Func<string, Type?>? typeResolver,
            ref string? elementName,
            ref RelativeSource? relSource,
            out string remainingPath,
            out int negateCount)
        {
            negateCount = 0;
            var s = raw.Trim();
            while (s.StartsWith('!'))
            {
                negateCount++;
                s = s.Substring(1).TrimStart();
            }

            if (s.StartsWith('#'))
            {
                int dot = FindNextPathSplit(s, 1);
                if (dot < 0)
                {
                    elementName = s.Substring(1);
                    remainingPath = string.Empty;
                }
                else
                {
                    elementName = s.Substring(1, dot - 1);
                    remainingPath = s[dot] == '?' ? s.Substring(dot) : s.Substring(dot + 1);
                }
                return;
            }

            if (s.StartsWith("$self", StringComparison.Ordinal))
            {
                relSource = new RelativeSource(RelativeSourceMode.Self);
                s = s.Substring(5);
                if (s.StartsWith('.')) s = s.Substring(1);
                remainingPath = s;
                return;
            }

            if (s.StartsWith("$templatedParent", StringComparison.Ordinal))
            {
                relSource = new RelativeSource(RelativeSourceMode.TemplatedParent);
                s = s.Substring(16);
                if (s.StartsWith('.')) s = s.Substring(1);
                remainingPath = s;
                return;
            }

            if (s.StartsWith("$parent", StringComparison.Ordinal))
            {
                var rs = new RelativeSource(RelativeSourceMode.FindAncestor) { AncestorLevel = 1 };
                int idx = 7;
                if (idx < s.Length && s[idx] == '[')
                {
                    int close = s.IndexOf(']', idx + 1);
                    if (close > idx)
                    {
                        var inside = s.Substring(idx + 1, close - idx - 1).Trim();
                        var parts = inside.Split(new[] { ',', ';' }, StringSplitOptions.RemoveEmptyEntries);
                        if (parts.Length == 1)
                        {
                            if (int.TryParse(parts[0].Trim(), NumberStyles.Integer, CultureInfo.InvariantCulture, out int lvl))
                                rs.AncestorLevel = lvl + 1;
                            else
                                rs.AncestorType = ResolveTypeStatic(parts[0].Trim(), typeResolver);
                        }
                        else if (parts.Length >= 2)
                        {
                            var tPart = parts[0].Trim();
                            if (!string.IsNullOrEmpty(tPart))
                                rs.AncestorType = ResolveTypeStatic(tPart, typeResolver);
                            if (int.TryParse(parts[1].Trim(), NumberStyles.Integer, CultureInfo.InvariantCulture, out int lvl))
                                rs.AncestorLevel = lvl + 1;
                        }
                        idx = close + 1;
                    }
                }
                relSource = rs;
                s = idx < s.Length ? s.Substring(idx) : string.Empty;
                if (s.StartsWith('.')) s = s.Substring(1);
                remainingPath = s;
                return;
            }

            remainingPath = s;
        }

        private static int FindNextPathSplit(string s, int start)
        {
            for (int i = start; i < s.Length; i++)
            {
                if (s[i] == '.' || s[i] == '?') return i;
            }
            return -1;
        }

        private void AttachParentDataContextObserver(StyledElement host)
        {
            if (_parentObserved != null)
            {
                _parentObserved.DataContextChanged -= OnDataContextOrTreeChanged;
                _parentObserved = null;
            }
            var parent = host.Parent ?? (host is Visual v ? v.VisualParent as StyledElement : null);
            if (parent != null)
            {
                _parentObserved = parent;
                parent.DataContextChanged += OnDataContextOrTreeChanged;
            }
        }

        private static BindingMode ResolveMode(BindingMode m, AvaloniaProperty prop)
        {
            if (m != BindingMode.Default) return m;
            var meta = prop.GetMetadata(prop.OwnerType).DefaultBindingMode;
            return meta == BindingMode.Default ? BindingMode.OneWay : meta;
        }

        private void OnDataContextOrTreeChanged(object? sender, EventArgs e) => ResolveAndUpdate();

        private void OnTreeChanged(object? sender, LogicalTree.LogicalTreeAttachmentEventArgs e)
        {
            if (_targetProperty == StyledElement.DataContextProperty && _target is StyledElement se)
                AttachParentDataContextObserver(se);
            if (_relativeSource?.Mode == RelativeSourceMode.FindAncestor || _elementName != null || _targetProperty == StyledElement.DataContextProperty)
                ResolveAndUpdate();
        }

        private void OnVisualTreeChanged(object? sender, VisualTreeAttachmentEventArgs e)
        {
            if (_targetProperty == StyledElement.DataContextProperty && _target is StyledElement se)
                AttachParentDataContextObserver(se);
            if (_relativeSource?.Mode == RelativeSourceMode.FindAncestor || _elementName != null || _targetProperty == StyledElement.DataContextProperty)
                ResolveAndUpdate();
        }

        private void OnTargetPropertyChanged(object? sender, AvaloniaPropertyChangedEventArgs e)
        {
            if (_updating || _disposed || e.Property != _targetProperty) return;
            UpdateSource();
        }

        private bool IsHostAttachedToVisualTree()
        {
            var vis = _target as Visual ?? _anchor as Visual;
            return vis != null && vis.VisualRoot != null;
        }

        private object? ResolveSource(out bool missingAncestorWhileAttached)
        {
            missingAncestorWhileAttached = false;
            if (_explicitSource != null) return _explicitSource;

            var hostSe = _target as StyledElement ?? _anchor;
            if (!string.IsNullOrEmpty(_elementName))
            {
                var scope = hostSe?.FindNameScope() ?? _anchorScope;
                if (scope != null) return scope.Find(_elementName);
                return null;
            }

            if (_relativeSource != null)
            {
                switch (_relativeSource.Mode)
                {
                    case RelativeSourceMode.Self:
                        return _target;
                    case RelativeSourceMode.TemplatedParent:
                        return hostSe?.TemplatedParent;
                    case RelativeSourceMode.DataContext:
                        return ResolveDataContext(hostSe);
                    case RelativeSourceMode.FindAncestor:
                    {
                        var found = FindAncestor(_target, _anchor, _relativeSource.AncestorType, _relativeSource.AncestorLevel, _relativeSource.Tree);
                        if (found == null && IsHostAttachedToVisualTree())
                            missingAncestorWhileAttached = true;
                        return found;
                    }
                    default:
                        return ResolveDataContext(hostSe);
                }
            }

            return ResolveDataContext(hostSe);
        }

        private object? ResolveDataContext(StyledElement? hostSe)
        {
            if (hostSe == null)
            {
                if (_targetProperty != StyledElement.DataContextProperty)
                    return _target.GetValue(StyledElement.DataContextProperty);
                return null;
            }
            if (_targetProperty == StyledElement.DataContextProperty && ReferenceEquals(hostSe, _target))
            {
                var p = hostSe.Parent ?? (hostSe is Visual v ? v.VisualParent as StyledElement : null);
                return p?.DataContext;
            }
            return hostSe.DataContext;
        }

        private static object? FindAncestor(AvaloniaObject target, StyledElement? anchor, Type? ancestorType, int level, TreeType tree)
        {
            int needed = Math.Max(1, level);
            int found = 0;

            if (tree == TreeType.Visual && (target as Visual ?? anchor as Visual) is Visual startVis)
            {
                for (Visual? cur = startVis.VisualParent; cur != null; cur = cur.VisualParent)
                {
                    if (ancestorType == null || ancestorType.IsInstanceOfType(cur))
                    {
                        if (++found >= needed) return cur;
                    }
                }
            }

            found = 0;
            var startLog = target as ILogical ?? anchor as ILogical;
            for (var cur = startLog?.LogicalParent; cur != null; cur = cur.LogicalParent)
            {
                if (ancestorType == null || ancestorType.IsInstanceOfType(cur))
                {
                    if (++found >= needed) return cur;
                }
            }
            return null;
        }

        private void ClearSubscriptions(bool clearStreams = false)
        {
            for (int i = 0; i < _subscribedInpcs.Count; i++)
                _subscribedInpcs[i].PropertyChanged -= _weakProxy.OnInpcChanged;
            _subscribedInpcs.Clear();
            for (int i = 0; i < _subscribedAos.Count; i++)
                _subscribedAos[i].PropertyChanged -= _weakProxy.OnAoChanged;
            _subscribedAos.Clear();
            if (clearStreams)
            {
                foreach (var entry in _streamCache.Values)
                    entry.Subscription?.Dispose();
                _streamCache.Clear();
            }
        }

        private void TrackObject(object? obj)
        {
            if (obj is INotifyPropertyChanged inpc && !_subscribedInpcs.Contains(inpc))
            {
                _subscribedInpcs.Add(inpc);
                inpc.PropertyChanged += _weakProxy.OnInpcChanged;
            }
            if (obj is AvaloniaObject ao && !_subscribedAos.Contains(ao))
            {
                _subscribedAos.Add(ao);
                ao.PropertyChanged += _weakProxy.OnAoChanged;
            }
        }

        private bool _inUpdateSource;
        private bool _sourceChangedDuringUpdateSource;

        private void OnSourcePropertyChanged(object? sender, PropertyChangedEventArgs e)
        {
            if (_disposed) return;
            if (_updating)
            {
                if (_inUpdateSource) _sourceChangedDuringUpdateSource = true;
                return;
            }
            UpdateTarget();
        }

        private void OnSourceAoPropertyChanged(object? sender, AvaloniaPropertyChangedEventArgs e)
        {
            if (_disposed) return;
            if (_updating)
            {
                if (_inUpdateSource) _sourceChangedDuringUpdateSource = true;
                return;
            }
            UpdateTarget();
        }

        private void ResolveAndUpdate()
        {
            if (_disposed) return;
            if (_mode == BindingMode.OneTime && _oneTimeApplied) return;
            if (_mode == BindingMode.OneWayToSource)
                UpdateSource();
            else
                UpdateTarget();
        }

        private static bool TryApplyNegation(object? value, int count, out object? result)
        {
            result = value;
            if (count <= 0) return true;
            bool b;
            if (value is null)
            {
                b = false;
            }
            else if (value is bool bv)
            {
                b = bv;
            }
            else if (value is string s)
            {
                if (!bool.TryParse(s, out b))
                {
                    result = null;
                    return false;
                }
            }
            else if (value is sbyte or byte or short or ushort or int or uint or long or ulong or float or double or decimal)
            {
                double d = Convert.ToDouble(value, CultureInfo.InvariantCulture);
                b = d != 0.0;
            }
            else
            {
                result = null;
                return false;
            }
            for (int i = 0; i < count; i++) b = !b;
            result = b;
            return true;
        }

        internal static string NormalizeStringFormat(string fmt)
        {
            if (fmt.StartsWith("{}", StringComparison.Ordinal))
                fmt = fmt.Substring(2);
            return fmt.Replace("\\{", "{").Replace("\\}", "}");
        }

        public override void UpdateTarget()
        {
            if (_disposed || _updating || _inStreamSubscribe || _targetProperty == null) return;
            if (_mode == BindingMode.OneTime && _oneTimeApplied) return;

            ClearSubscriptions(clearStreams: false);
            var src = ResolveSource(out bool missingAncestorWhileAttached);

            if (missingAncestorWhileAttached)
            {
                var ancErr = new BindingChainException(
                    $"Could not find ancestor of type '{_relativeSource?.AncestorType?.Name}'.",
                    _originalPath,
                    "$parent");
                LogBindingError(ancErr);
                DeliverError(ancErr);
                return;
            }

            if (src is null)
            {
                if (_templateProp != null || _relativeSource?.Mode == RelativeSourceMode.TemplatedParent)
                {
                    if (!ReferenceEquals(_fallbackValue, AvaloniaProperty.UnsetValue))
                        DeliverValue(_fallbackValue);
                    return;
                }
                if (_valueSink != null)
                {
                    object? sinkVal = string.IsNullOrEmpty(_path) || _path == "."
                        ? (ReferenceEquals(_targetNullValue, AvaloniaProperty.UnsetValue) ? null : _targetNullValue)
                        : (!ReferenceEquals(_fallbackValue, AvaloniaProperty.UnsetValue) ? _fallbackValue : AvaloniaProperty.UnsetValue);
                    DeliverValue(sinkVal);
                    return;
                }
                if (!ReferenceEquals(_fallbackValue, AvaloniaProperty.UnsetValue))
                    DeliverValue(_fallbackValue);
                return;
            }

            TrackObject(src);

            var eval = EvaluatePath(src, _path, _templateProp, _typeResolver, _isCompiled, TrackObject, UnwrapOrSubscribeStream);

            if (eval.Error != null)
            {
                var err = new BindingChainException(eval.Error, _originalPath, eval.ErrorPoint ?? string.Empty);
                LogBindingError(err);
                DeliverError(err);
                return;
            }

            object? raw = eval.Value;
            if (ReferenceEquals(raw, AvaloniaProperty.UnsetValue))
            {
                if (!ReferenceEquals(_fallbackValue, AvaloniaProperty.UnsetValue))
                    DeliverValue(_fallbackValue);
                return;
            }

            if (_negateCount > 0)
            {
                if (!TryApplyNegation(raw, _negateCount, out raw))
                {
                    DeliverError(new BindingChainException($"Cannot negate value '{eval.Value}'.", _originalPath, _originalPath));
                    return;
                }
            }

            if (_converter != null)
            {
                raw = _converter.Convert(raw, _targetProperty.PropertyType, _converterParam, _converterCulture ?? CultureInfo.CurrentCulture);
                if (ReferenceEquals(raw, BindingOperations.DoNothing))
                    return;
                if (ReferenceEquals(raw, AvaloniaProperty.UnsetValue))
                {
                    if (!ReferenceEquals(_fallbackValue, AvaloniaProperty.UnsetValue))
                        raw = _fallbackValue;
                    else
                    {
                        DeliverValue(AvaloniaProperty.UnsetValue);
                        return;
                    }
                }
            }
            if (raw is null && !ReferenceEquals(_targetNullValue, AvaloniaProperty.UnsetValue))
                raw = _targetNullValue;
            if (!string.IsNullOrEmpty(_stringFormat) && raw != null)
            {
                var fmt = NormalizeStringFormat(_stringFormat);
                raw = fmt.Contains('{')
                    ? string.Format(_converterCulture ?? CultureInfo.CurrentCulture, fmt, raw)
                    : string.Format(_converterCulture ?? CultureInfo.CurrentCulture, "{0:" + fmt + "}", raw);
            }

            if (_mode == BindingMode.OneTime)
                _oneTimeApplied = true;

            DeliverValue(raw);
        }

        private object? UnwrapOrSubscribeStream(object streamObj)
        {
            if (streamObj is System.Threading.Tasks.Task task)
            {
                if (task.IsCompletedSuccessfully)
                {
                    var resProp = task.GetType().GetProperty("Result");
                    return resProp?.GetValue(task);
                }
                if (!_streamCache.TryGetValue(streamObj, out var taskEntry))
                {
                    taskEntry = new StreamEntry();
                    _streamCache[streamObj] = taskEntry;
                }
                if (!taskEntry.TaskHooked && !task.IsCompleted)
                {
                    taskEntry.TaskHooked = true;
                    task.ContinueWith(static (_, st) => ((WeakSourceProxy)st!).OnTaskCompleted(), _weakProxy, System.Threading.Tasks.TaskScheduler.Default);
                }
                return AvaloniaProperty.UnsetValue;
            }

            if (_streamCache.TryGetValue(streamObj, out var existing))
                return existing.HasValue ? existing.LatestValue : AvaloniaProperty.UnsetValue;

            var obsIface = streamObj.GetType().GetInterfaces()
                .FirstOrDefault(i => i.IsGenericType && i.GetGenericTypeDefinition() == typeof(IObservable<>));
            if (obsIface != null)
            {
                var entry = new StreamEntry();
                _streamCache[streamObj] = entry;
                var elemType = obsIface.GetGenericArguments()[0];
                var obsType = typeof(StreamObserver<>).MakeGenericType(elemType);
                var observer = Activator.CreateInstance(obsType, _weakProxy, entry)!;
                var subMethod = obsIface.GetMethod("Subscribe");
                _inStreamSubscribe = true;
                try
                {
                    if (subMethod?.Invoke(streamObj, new[] { observer }) is IDisposable d)
                        entry.Subscription = d;
                }
                finally
                {
                    _inStreamSubscribe = false;
                }
                return entry.HasValue ? entry.LatestValue : AvaloniaProperty.UnsetValue;
            }
            return streamObj;
        }

        private sealed class StreamObserver<T>(WeakSourceProxy proxy, StreamEntry entry) : IObserver<T>
        {
            public void OnCompleted() { }
            public void OnError(Exception error) { }
            public void OnNext(T value) => proxy.OnStreamValue(entry, value);
        }

        private void LogBindingError(BindingChainException err)
        {
            Logging.Logger.TryGet(Logging.LogEventLevel.Warning, Logging.LogArea.Binding)?
                .Log(_target, "An error occurred binding {Property} to {Expression} at {ExpressionErrorPoint}: {Message}",
                    _targetProperty, err.Expression, err.ExpressionErrorPoint, err.Message);
        }

        private void DeliverError(BindingChainException err)
        {
            _updating = true;
            try
            {
                var notif = !ReferenceEquals(_fallbackValue, AvaloniaProperty.UnsetValue)
                    ? new BindingNotification(err, BindingErrorType.Error, _fallbackValue)
                    : new BindingNotification(err, BindingErrorType.Error);
                if (_valueSink != null)
                    _valueSink(notif);
                else
                    _target.ApplyUntypedBindingValueInternal(_targetProperty!, notif, _priority);
            }
            finally { _updating = false; }
        }

        private void DeliverValue(object? raw)
        {
            _updating = true;
            try
            {
                if (_valueSink != null)
                {
                    _valueSink(raw);
                }
                else
                {
                    if (raw != null
                        && !ReferenceEquals(raw, AvaloniaProperty.UnsetValue)
                        && !ReferenceEquals(raw, BindingOperations.DoNothing)
                        && raw is not BindingNotification
                        && !_targetProperty!.IsValidValue(raw)
                        && !AvaloniaObject.TryConvertForSetValue(raw, _targetProperty.PropertyType, out _)
                        && !ReferenceEquals(_fallbackValue, AvaloniaProperty.UnsetValue))
                    {
                        raw = _fallbackValue;
                    }
                    _target.ApplyUntypedBindingValueInternal(_targetProperty!, raw, _priority);
                }
            }
            finally { _updating = false; }
        }

        public override void UpdateSource()
        {
            if (_disposed || _updating || _targetProperty == null) return;
            var src = ResolveSource(out _);
            if (src is null) return;
            if (_templateProp == null && (string.IsNullOrEmpty(_path) || _path == ".")) return;
            var val = _target.GetValue(_targetProperty);
            if (_converter != null)
            {
                var destType = _templateProp?.PropertyType ?? typeof(object);
                val = _converter.ConvertBack(val, destType, _converterParam, _converterCulture ?? CultureInfo.CurrentCulture);
            }
            if (ReferenceEquals(val, BindingOperations.DoNothing) || ReferenceEquals(val, AvaloniaProperty.UnsetValue)) return;
            if (_negateCount > 0 && TryApplyNegation(val, _negateCount, out var negVal)) val = negVal;
            _updating = true;
            _inUpdateSource = true;
            _sourceChangedDuringUpdateSource = false;
            try
            {
                if (_templateProp != null && src is AvaloniaObject tao)
                    tao.SetValue(_templateProp, val);
                else
                    TryWritePath(src, _path, val);
            }
            finally
            {
                _inUpdateSource = false;
                _updating = false;
            }
            if (_sourceChangedDuringUpdateSource && !_disposed && _mode == BindingMode.TwoWay)
            {
                _sourceChangedDuringUpdateSource = false;
                UpdateTarget();
            }
        }

        internal readonly struct PathEvalResult
        {
            public object? Value { get; init; }
            public string? Error { get; init; }
            public string? ErrorPoint { get; init; }
        }

        private readonly struct PathStep
        {
            public string Raw { get; init; }
            public bool NullConditional { get; init; }
            public string? CastTypeName { get; init; }
            public bool IsStream { get; init; }
            public string? IndexStr { get; init; }
            public string? AttachedOwner { get; init; }
            public string MemberName { get; init; }
        }

        private static List<PathStep> TokenizePath(string path)
        {
            var steps = new List<PathStep>();
            int i = 0;
            int len = path.Length;
            bool nextNullCond = false;

            while (i < len)
            {
                while (i < len && char.IsWhiteSpace(path[i])) i++;
                if (i >= len) break;

                if (path[i] == '?')
                {
                    nextNullCond = true;
                    i++;
                    if (i < len && path[i] == '.') i++;
                    continue;
                }
                if (path[i] == '.')
                {
                    i++;
                    continue;
                }

                // Cast syntax: ((local:DerivedSecond)Second) or ((Type)Prop)
                if (path[i] == '(' && i + 1 < len && path[i + 1] == '(')
                {
                    int closeType = path.IndexOf(')', i + 2);
                    int closeOuter = closeType > 0 ? FindMatchingParen(path, i) : -1;
                    if (closeType > 0 && closeOuter > closeType)
                    {
                        var castType = path.Substring(i + 2, closeType - (i + 2)).Trim();
                        var innerExpr = path.Substring(closeType + 1, closeOuter - (closeType + 1)).Trim();
                        bool isStream = false;
                        i = closeOuter + 1;
                        if (i < len && path[i] == '^') { isStream = true; i++; }
                        // First evaluate inner expression, then cast
                        foreach (var innerStep in TokenizePath(innerExpr))
                            steps.Add(innerStep);
                        steps.Add(new PathStep { Raw = $"({castType})", CastTypeName = castType, NullConditional = nextNullCond, IsStream = isStream, MemberName = string.Empty });
                        nextNullCond = false;
                        continue;
                    }
                }

                // Attached property: (Grid.Row) or (local:Owner.Prop)
                if (path[i] == '(')
                {
                    int close = FindMatchingParen(path, i);
                    if (close > i)
                    {
                        var inside = path.Substring(i + 1, close - i - 1).Trim();
                        int dot = inside.LastIndexOf('.');
                        bool isStream = false;
                        i = close + 1;
                        if (i < len && path[i] == '^') { isStream = true; i++; }
                        if (dot > 0)
                        {
                            steps.Add(new PathStep
                            {
                                Raw = $"({inside})",
                                AttachedOwner = inside.Substring(0, dot).Trim(),
                                MemberName = inside.Substring(dot + 1).Trim(),
                                NullConditional = nextNullCond,
                                IsStream = isStream,
                            });
                            nextNullCond = false;
                            continue;
                        }
                    }
                }

                // Normal member / indexer / stream segment
                int start = i;
                while (i < len && path[i] != '.' && path[i] != '?')
                {
                    if (path[i] == '[')
                    {
                        int closeB = path.IndexOf(']', i + 1);
                        if (closeB > i) { i = closeB + 1; continue; }
                    }
                    i++;
                }
                var token = path.Substring(start, i - start).Trim();
                if (string.IsNullOrEmpty(token)) continue;

                bool stream = false;
                if (token.EndsWith('^'))
                {
                    stream = true;
                    token = token.Substring(0, token.Length - 1);
                }
                string? idxStr = null;
                int bIdx = token.IndexOf('[');
                if (bIdx >= 0 && token.EndsWith(']'))
                {
                    idxStr = token.Substring(bIdx + 1, token.Length - bIdx - 2);
                    token = token.Substring(0, bIdx);
                }
                steps.Add(new PathStep
                {
                    Raw = token,
                    MemberName = token,
                    IndexStr = idxStr,
                    NullConditional = nextNullCond,
                    IsStream = stream,
                });
                nextNullCond = false;
            }
            return steps;
        }

        private static int FindMatchingParen(string s, int openIdx)
        {
            int depth = 0;
            for (int i = openIdx; i < s.Length; i++)
            {
                if (s[i] == '(') depth++;
                else if (s[i] == ')') { depth--; if (depth == 0) return i; }
            }
            return -1;
        }

        internal static PathEvalResult EvaluatePath(
            object? root,
            string path,
            AvaloniaProperty? directProp,
            Func<string, Type?>? typeResolver,
            bool isCompiled,
            Action<object?>? trackObject,
            Func<object, object?>? unwrapStream)
        {
            if (root is null)
                return new PathEvalResult { Value = null };
            if (directProp != null && root is AvaloniaObject rao)
                return new PathEvalResult { Value = rao.GetValue(directProp) };
            if (string.IsNullOrEmpty(path) || path == ".")
                return new PathEvalResult { Value = root };

            var steps = TokenizePath(path);
            object? cur = root;
            string prevName = string.Empty;
            bool shortCircuited = false;
            Type? declaredPropertyType = null;

            for (int i = 0; i < steps.Count; i++)
            {
                var step = steps[i];

                if (ReferenceEquals(cur, AvaloniaProperty.UnsetValue))
                    return new PathEvalResult { Value = AvaloniaProperty.UnsetValue };

                // Cast step (casting null yields null and lets a following ?. short-circuit cleanly)
                if (step.CastTypeName != null)
                {
                    if (cur is null)
                    {
                        prevName = step.Raw;
                        continue;
                    }
                    var castT = ResolveTypeStatic(step.CastTypeName, typeResolver);
                    if (castT != null && !castT.IsInstanceOfType(cur))
                    {
                        return new PathEvalResult
                        {
                            Error = $"Unable to cast object of type '{cur.GetType().Name}' to type '{castT.Name}'.",
                            ErrorPoint = step.Raw,
                        };
                    }
                    prevName = step.Raw;
                    if (step.IsStream && cur != null)
                        cur = UnwrapStream(cur, unwrapStream);
                    continue;
                }

                if (cur is null)
                {
                    if (step.NullConditional || shortCircuited)
                    {
                        shortCircuited = true;
                        return new PathEvalResult { Value = null };
                    }
                    var errPoint = string.IsNullOrEmpty(prevName) ? step.MemberName : prevName;
                    return new PathEvalResult
                    {
                        Error = $"Null value in expression at '{errPoint}'.",
                        ErrorPoint = errPoint,
                    };
                }

                // Attached property step: (Grid.Row)
                if (step.AttachedOwner != null)
                {
                    var ownerType = ResolveTypeStatic(step.AttachedOwner, typeResolver);
                    if (ownerType != null && cur is AvaloniaObject curAo)
                    {
                        RuntimeHelpers.RunClassConstructor(ownerType.TypeHandle);
                        var fi = ownerType.GetField(step.MemberName + "Property", BindingFlags.Public | BindingFlags.Static | BindingFlags.FlattenHierarchy);
                        if (fi?.GetValue(null) is AvaloniaProperty attachedProp)
                        {
                            cur = curAo.GetValue(attachedProp);
                            prevName = step.Raw;
                            declaredPropertyType = attachedProp.PropertyType;
                            trackObject?.Invoke(cur);
                            if (step.IsStream && cur != null) cur = UnwrapStream(cur, unwrapStream);
                            continue;
                        }
                    }
                    return new PathEvalResult { Error = $"Could not find attached property '{step.Raw}'.", ErrorPoint = step.Raw };
                }

                // Nullable<T>.Value / HasValue in compiled binding mode when boxed value is non-null
                if (isCompiled && declaredPropertyType != null && Nullable.GetUnderlyingType(declaredPropertyType) != null)
                {
                    if (step.MemberName == "HasValue" && !step.NullConditional)
                    {
                        cur = true;
                        declaredPropertyType = typeof(bool);
                        prevName = step.MemberName;
                        continue;
                    }
                    if (step.MemberName == "Value" && !step.NullConditional)
                    {
                        declaredPropertyType = Nullable.GetUnderlyingType(declaredPropertyType);
                        prevName = step.MemberName;
                        continue;
                    }
                }

                if (!string.IsNullOrEmpty(step.MemberName))
                {
                    bool resolved = false;
                    if (cur is AvaloniaObject ao)
                    {
                        var ap = AvaloniaPropertyRegistry.Instance.FindRegistered(ao, step.MemberName);
                        if (ap != null)
                        {
                            cur = ao.GetValue(ap);
                            declaredPropertyType = ap.PropertyType;
                            resolved = true;
                        }
                    }
                    if (!resolved)
                    {
                        var pi = cur.GetType().GetProperty(step.MemberName, BindingFlags.Public | BindingFlags.Instance);
                        if (pi != null && pi.GetIndexParameters().Length == 0)
                        {
                            cur = pi.GetValue(cur);
                            declaredPropertyType = pi.PropertyType;
                            resolved = true;
                        }
                    }
                    if (!resolved)
                    {
                        var fi = cur.GetType().GetField(step.MemberName, BindingFlags.Public | BindingFlags.Instance);
                        if (fi != null)
                        {
                            cur = fi.GetValue(cur);
                            declaredPropertyType = fi.FieldType;
                            resolved = true;
                        }
                    }
                    if (!resolved)
                    {
                        var mi = cur.GetType().GetMethod(step.MemberName, BindingFlags.Public | BindingFlags.Instance);
                        if (mi != null)
                        {
                            cur = mi;
                            declaredPropertyType = typeof(MethodInfo);
                            resolved = true;
                        }
                    }
                    if (!resolved)
                    {
                        return new PathEvalResult
                        {
                            Error = $"Could not find property '{step.MemberName}' on '{cur.GetType().Name}'.",
                            ErrorPoint = step.MemberName,
                        };
                    }
                    prevName = step.MemberName;
                    trackObject?.Invoke(cur);
                }

                if (step.IndexStr != null)
                {
                    if (cur is null)
                    {
                        if (step.NullConditional) return new PathEvalResult { Value = null };
                        return new PathEvalResult { Error = $"Null value before indexer '[{step.IndexStr}]'.", ErrorPoint = prevName };
                    }
                    if (!TryApplyIndexer(cur, step.IndexStr, out var indexed))
                    {
                        return new PathEvalResult { Error = $"Indexer '[{step.IndexStr}]' failed.", ErrorPoint = $"[{step.IndexStr}]" };
                    }
                    cur = indexed;
                    declaredPropertyType = null;
                    trackObject?.Invoke(cur);
                }

                if (step.IsStream)
                {
                    if (cur is null)
                    {
                        if (step.NullConditional) return new PathEvalResult { Value = null };
                        return new PathEvalResult { Error = $"Null stream at '{prevName}'.", ErrorPoint = prevName };
                    }
                    cur = UnwrapStream(cur, unwrapStream);
                    declaredPropertyType = null;
                    if (!ReferenceEquals(cur, AvaloniaProperty.UnsetValue))
                        trackObject?.Invoke(cur);
                }
            }

            return new PathEvalResult { Value = cur };
        }

        private static object? UnwrapStream(object streamObj, Func<object, object?>? unwrapStream)
        {
            if (unwrapStream != null)
                return unwrapStream(streamObj);
            if (streamObj is System.Threading.Tasks.Task task && task.IsCompletedSuccessfully)
                return task.GetType().GetProperty("Result")?.GetValue(task);
            return AvaloniaProperty.UnsetValue;
        }

        private static bool TryApplyIndexer(object cur, string indexStr, out object? result)
        {
            result = null;
            var trimmed = indexStr.Trim().Trim('\'', '"');
            if (int.TryParse(trimmed, NumberStyles.Integer, CultureInfo.InvariantCulture, out int idx))
            {
                if (cur is Array arr)
                {
                    if (idx < 0 || idx >= arr.Length) return false;
                    result = arr.GetValue(idx);
                    return true;
                }
                if (cur is IList list)
                {
                    if (idx < 0 || idx >= list.Count) return false;
                    result = list[idx];
                    return true;
                }
            }
            var itemProp = cur.GetType().GetProperty("Item", BindingFlags.Public | BindingFlags.Instance);
            if (itemProp != null)
            {
                var pType = itemProp.GetIndexParameters().FirstOrDefault()?.ParameterType;
                var keyObj = pType == typeof(int) && int.TryParse(trimmed, NumberStyles.Integer, CultureInfo.InvariantCulture, out int k)
                    ? (object)k : trimmed;
                result = itemProp.GetValue(cur, new[] { keyObj });
                return true;
            }
            return false;
        }

        private static Type? ResolveTypeStatic(string typeName, Func<string, Type?>? typeResolver)
        {
            if (typeResolver != null)
            {
                var resolved = typeResolver(typeName);
                if (resolved != null) return resolved;
            }
            int colon = typeName.IndexOf(':');
            var shortName = colon >= 0 ? typeName.Substring(colon + 1) : typeName;
            foreach (var asm in AppDomain.CurrentDomain.GetAssemblies())
            {
                if (asm.IsDynamic) continue;
                var exact = asm.GetType(shortName, false);
                if (exact != null) return exact;
                foreach (var ns in new[] { "Avalonia.Controls", "Avalonia.Controls.Primitives", "Avalonia.Controls.Shapes", "Avalonia.Layout", "Avalonia.Media", "Avalonia" })
                {
                    var t = asm.GetType($"{ns}.{shortName}", false);
                    if (t != null) return t;
                }
            }
            foreach (var asm in AppDomain.CurrentDomain.GetAssemblies())
            {
                if (asm.IsDynamic) continue;
                Type[] types;
                try { types = asm.GetTypes(); } catch { continue; }
                for (int i = 0; i < types.Length; i++)
                    if (types[i].Name == shortName) return types[i];
            }
            return null;
        }

        internal static bool TryReadPath(object? root, string path, AvaloniaProperty? directProp, out object? value)
        {
            var r = EvaluatePath(root, path, directProp, null, false, null, null);
            value = r.Value;
            return r.Error == null && root != null;
        }

        private static void TryWritePath(object root, string path, object? value)
        {
            var segs = path.Split('.', StringSplitOptions.RemoveEmptyEntries);
            object? cur = root;
            for (int i = 0; i < segs.Length - 1; i++)
            {
                if (cur is null) return;
                var s = segs[i].TrimEnd('?');
                cur = cur.GetType().GetProperty(s, BindingFlags.Public | BindingFlags.Instance)?.GetValue(cur);
            }
            if (cur is null) return;
            var last = segs[^1].TrimEnd('?');
            if (cur is AvaloniaObject ao)
            {
                var ap = AvaloniaPropertyRegistry.Instance.FindRegistered(ao, last);
                if (ap != null) { ao.SetValue(ap, value); return; }
            }
            var pi = cur.GetType().GetProperty(last, BindingFlags.Public | BindingFlags.Instance);
            if (pi != null && pi.CanWrite)
                pi.SetValue(cur, FerroTypeConverter.Convert(value, pi.PropertyType));
        }

        public override void Dispose()
        {
            if (_disposed) return;
            _disposed = true;
            ClearSubscriptions(clearStreams: true);
            if (_parentObserved != null)
            {
                _parentObserved.DataContextChanged -= OnDataContextOrTreeChanged;
                _parentObserved = null;
            }
            var hostSe = _target as StyledElement ?? _anchor;
            if (hostSe != null)
            {
                hostSe.DataContextChanged -= OnDataContextOrTreeChanged;
                hostSe.AttachedToLogicalTree -= OnTreeChanged;
                hostSe.DetachedFromLogicalTree -= OnTreeChanged;
                hostSe.PropertyChanged -= OnHostTemplatedParentChanged;
            }
            if ((_target as Visual ?? _anchor as Visual) is Visual vis)
            {
                vis.AttachedToVisualTree -= OnVisualTreeChanged;
                vis.DetachedFromVisualTree -= OnVisualTreeChanged;
            }
            _target.PropertyChanged -= OnTargetPropertyChanged;
        }
    }

    internal sealed class FerroMultiBindingExpression : BindingExpressionBase
    {
        private readonly AvaloniaObject _target;
        private readonly MultiBinding _multi;
        private readonly Action<object?>? _valueSink;
        private readonly object?[] _values;
        private readonly bool[] _hasValue;
        private readonly List<BindingExpressionBase> _childExpressions = new();
        private bool _disposed;

        public FerroMultiBindingExpression(
            AvaloniaObject target,
            AvaloniaProperty targetProperty,
            MultiBinding multi,
            BindingPriority? priorityOverride = null,
            Action<object?>? valueSink = null)
        {
            _target = target;
            _targetProperty = targetProperty;
            _multi = multi;
            _priority = priorityOverride ?? multi.Priority;
            _valueSink = valueSink;

            int count = multi.Bindings.Count;
            _values = new object?[count];
            _hasValue = new bool[count];
            for (int i = 0; i < count; i++)
                _values[i] = AvaloniaProperty.UnsetValue;

            for (int i = 0; i < count; i++)
            {
                var childBinding = multi.Bindings[i];
                if (childBinding is null) continue;
                int slot = i;
                var expr = childBinding.CreateExpression(target, targetProperty, _priority, val => OnChildValue(slot, val));
                _childExpressions.Add(expr);
            }
        }

        private void OnChildValue(int index, object? value)
        {
            if (_disposed) return;
            if (ReferenceEquals(value, BindingOperations.DoNothing)) return;
            if (value is BindingNotification bn)
                value = bn.HasValue ? bn.Value : AvaloniaProperty.UnsetValue;
            _values[index] = value;
            _hasValue[index] = true;
            Evaluate();
        }

        public override void UpdateTarget()
        {
            if (_disposed) return;
            for (int i = 0; i < _childExpressions.Count; i++)
                _childExpressions[i].UpdateTarget();
            Evaluate();
        }

        private void Evaluate()
        {
            if (_disposed || _targetProperty is null) return;
            for (int i = 0; i < _hasValue.Length; i++)
            {
                if (!_hasValue[i])
                    return;
            }

            object? result;
            bool allowStringFormat = !string.IsNullOrEmpty(_multi.StringFormat)
                && (_targetProperty.PropertyType == typeof(string) || _targetProperty.PropertyType == typeof(object));
            if (_multi.Converter != null)
            {
                result = _multi.Converter.Convert(_values, _targetProperty.PropertyType, _multi.ConverterParameter, _multi.ConverterCulture ?? CultureInfo.CurrentCulture);
                if (allowStringFormat
                    && !ReferenceEquals(result, AvaloniaProperty.UnsetValue)
                    && !ReferenceEquals(result, BindingOperations.DoNothing)
                    && result != null)
                {
                    var fmt = FerroBindingExpression.NormalizeStringFormat(_multi.StringFormat!);
                    result = fmt.Contains('{')
                        ? string.Format(_multi.ConverterCulture ?? CultureInfo.CurrentCulture, fmt, result)
                        : string.Format(_multi.ConverterCulture ?? CultureInfo.CurrentCulture, "{0:" + fmt + "}", result);
                }
            }
            else if (allowStringFormat)
            {
                var fmt = FerroBindingExpression.NormalizeStringFormat(_multi.StringFormat!);
                result = string.Format(_multi.ConverterCulture ?? CultureInfo.CurrentCulture, fmt, _values);
            }
            else if (_targetProperty.PropertyType.IsAssignableFrom(typeof(object?[])))
            {
                result = _values.ToArray();
            }
            else
            {
                result = AvaloniaProperty.UnsetValue;
            }

            if (ReferenceEquals(result, BindingOperations.DoNothing))
                return;

            if (ReferenceEquals(result, AvaloniaProperty.UnsetValue))
            {
                if (!ReferenceEquals(_multi.FallbackValue, AvaloniaProperty.UnsetValue))
                    result = _multi.FallbackValue;
                else
                {
                    if (_valueSink != null) _valueSink(AvaloniaProperty.UnsetValue);
                    else _target.ApplyUntypedBindingValueInternal(_targetProperty, AvaloniaProperty.UnsetValue, _priority);
                    return;
                }
            }

            if (result is null && !ReferenceEquals(_multi.TargetNullValue, AvaloniaProperty.UnsetValue))
                result = _multi.TargetNullValue;

            if (_valueSink != null)
                _valueSink(result);
            else
                _target.ApplyUntypedBindingValueInternal(_targetProperty, result, _priority);
        }

        public override void Dispose()
        {
            if (_disposed) return;
            _disposed = true;
            for (int i = 0; i < _childExpressions.Count; i++)
                _childExpressions[i].Dispose();
            _childExpressions.Clear();
        }
    }
}

namespace Avalonia.Data.Converters
{
    public partial class FuncValueConverter<TIn, TOut>
    {
        private readonly Func<TIn?, TOut> _convert;
        private readonly Func<TOut?, TIn>? _convertBack;

        public FuncValueConverter(Func<TIn?, TOut> convert)
        {
            _convert = convert;
        }

        public FuncValueConverter(Func<TIn?, TOut> convert, Func<TOut?, TIn>? convertBack)
        {
            _convert = convert;
            _convertBack = convertBack;
        }

        public object? Convert(object? value, Type targetType, object? parameter, CultureInfo culture)
        {
            if (value is TIn tin) return _convert(tin);
            if (value is null && (!typeof(TIn).IsValueType || Nullable.GetUnderlyingType(typeof(TIn)) != null))
                return _convert(default);
            return AvaloniaProperty.UnsetValue;
        }

        public object? ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture)
        {
            if (_convertBack is null) return BindingOperations.DoNothing;
            if (value is TOut tout) return _convertBack(tout);
            if (value is null && (!typeof(TOut).IsValueType || Nullable.GetUnderlyingType(typeof(TOut)) != null))
                return _convertBack(default);
            return AvaloniaProperty.UnsetValue;
        }
    }

    public partial class FuncValueConverter<TIn, TParam, TOut>
    {
        private readonly Func<TIn?, TParam?, TOut>? _convert;
        private readonly Func<TOut?, TParam?, TIn>? _convertBack;

        protected internal FuncValueConverter() { }
        public FuncValueConverter(Func<TIn?, TParam?, TOut> convert) { _convert = convert; }
        public FuncValueConverter(Func<TIn?, TParam?, TOut> convert, Func<TOut?, TParam?, TIn>? convertBack = null)
        {
            _convert = convert;
            _convertBack = convertBack;
        }

        public object? Convert(object? value, Type targetType, object? parameter, CultureInfo culture)
        {
            if (_convert is null) return AvaloniaProperty.UnsetValue;
            TIn? tin = value is TIn v ? v : default;
            if (value != null && value is not TIn) return AvaloniaProperty.UnsetValue;
            TParam? tp = parameter is TParam p ? p : default;
            if (parameter != null && parameter is not TParam) return AvaloniaProperty.UnsetValue;
            return _convert(tin, tp);
        }

        public object? ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture)
        {
            if (_convertBack is null) return BindingOperations.DoNothing;
            TOut? tout = value is TOut v ? v : default;
            if (value != null && value is not TOut) return AvaloniaProperty.UnsetValue;
            TParam? tp = parameter is TParam p ? p : default;
            if (parameter != null && parameter is not TParam) return AvaloniaProperty.UnsetValue;
            return _convertBack(tout, tp);
        }
    }

    public partial class FuncMultiValueConverter<TIn, TOut>
    {
        private readonly Func<IEnumerable<TIn?>, TOut>? _convertEnum;
        private readonly Func<IReadOnlyList<TIn?>, TOut>? _convertList;

        public FuncMultiValueConverter(Func<IEnumerable<TIn?>, TOut> convert) { _convertEnum = convert; }
        public FuncMultiValueConverter(Func<IReadOnlyList<TIn?>, TOut> convert) { _convertList = convert; }

        public object? Convert(IList<object?> values, Type targetType, object? parameter, CultureInfo culture)
        {
            var list = new List<TIn?>(values.Count);
            for (int i = 0; i < values.Count; i++)
            {
                var v = values[i];
                if (v is TIn tin) list.Add(tin);
                else if (v is null && (!typeof(TIn).IsValueType || Nullable.GetUnderlyingType(typeof(TIn)) != null)) list.Add(default);
                else return AvaloniaProperty.UnsetValue;
            }
            if (_convertList != null) return _convertList(list);
            if (_convertEnum != null) return _convertEnum(list);
            return AvaloniaProperty.UnsetValue;
        }
    }

    public static partial class ObjectConverters
    {
        public static readonly IValueConverter IsNull = new FuncValueConverter<object?, bool>(x => x is null);
        public static readonly IValueConverter IsNotNull = new FuncValueConverter<object?, bool>(x => x is not null);
        public static readonly IValueConverter Equal = new FuncValueConverter<object?, object?, bool>((a, b) => a?.Equals(b) ?? b is null);
        public static readonly IValueConverter NotEqual = new FuncValueConverter<object?, object?, bool>((a, b) => !a?.Equals(b) ?? b is not null);
        public static readonly IMultiValueConverter AreAllNull = new FuncMultiValueConverter<object?, bool>(xs => xs.All(item => item is null));
        public static readonly IMultiValueConverter AreAnyNull = new FuncMultiValueConverter<object?, bool>(xs => xs.Any(item => item is null));
        public static readonly IMultiValueConverter AreAllEqual = new FuncMultiValueConverter<object?, bool>(AllEqualHelper);

        private static bool AllEqualHelper(IEnumerable<object?> values)
        {
            using var e = values.GetEnumerator();
            if (!e.MoveNext()) return true;
            var first = e.Current;
            if (first is null) return false;
            while (e.MoveNext())
            {
                var item = e.Current;
                if (item is null || !item.Equals(first)) return false;
            }
            return true;
        }
    }

    public static partial class StringConverters
    {
        public static readonly IValueConverter IsNullOrEmpty = new FuncValueConverter<string?, bool>(string.IsNullOrEmpty);
        public static readonly IValueConverter IsNotNullOrEmpty = new FuncValueConverter<string?, bool>(s => !string.IsNullOrEmpty(s));
    }

    public static partial class BoolConverters
    {
        public static readonly IMultiValueConverter And = new FuncMultiValueConverter<bool, bool>(xs => xs.All(x => x));
        public static readonly IMultiValueConverter Or = new FuncMultiValueConverter<bool, bool>(xs => xs.Any(x => x));
        public static readonly IValueConverter Not = new BoolNotConverter();

        private sealed class BoolNotConverter : IValueConverter
        {
            public object? Convert(object? value, Type targetType, object? parameter, CultureInfo culture)
                => value is bool b ? !b : AvaloniaProperty.UnsetValue;
            public object? ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture)
                => value is bool b ? !b : AvaloniaProperty.UnsetValue;
        }
    }

    public partial class StringFormatValueConverter
    {
        protected internal StringFormatValueConverter() { }
        public StringFormatValueConverter(string format, IValueConverter? inner) { Format = format; Inner = inner; }
        public string Format { get; } = string.Empty;
        public IValueConverter? Inner { get; }
        public object? Convert(object? value, Type targetType, object? parameter, CultureInfo culture)
        {
            if (Inner != null) value = Inner.Convert(value, targetType, parameter, culture);
            if (value == AvaloniaProperty.UnsetValue || value == BindingOperations.DoNothing) return value;
            return string.Format(culture, Format, value);
        }
        public object? ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture)
            => BindingOperations.DoNothing;
    }

    public partial class StringFormatMultiValueConverter
    {
        protected internal StringFormatMultiValueConverter() { }
        public StringFormatMultiValueConverter(string format, IMultiValueConverter? inner) { Format = format; Inner = inner; }
        public string Format { get; } = string.Empty;
        public IMultiValueConverter? Inner { get; }
        public object? Convert(IList<object?> values, Type targetType, object? parameter, CultureInfo culture)
        {
            if (Inner != null)
            {
                var single = Inner.Convert(values, targetType, parameter, culture);
                return string.Format(culture, Format, single);
            }
            var arr = new object?[values.Count];
            for (int i = 0; i < values.Count; i++) arr[i] = values[i];
            return string.Format(culture, Format, arr);
        }
    }
}
