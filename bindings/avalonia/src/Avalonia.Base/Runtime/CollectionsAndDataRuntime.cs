#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.ComponentModel;
using System.Globalization;
using System.Linq;
using System.Reflection;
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
            OnCountChanged();
            CollectionChanged?.Invoke(this, new NotifyCollectionChangedEventArgs(NotifyCollectionChangedAction.Add, item, idx));
        }

        public virtual void AddRange(IEnumerable<T> items)
        {
            if (items is null) return;
            var added = items.ToList();
            if (added.Count == 0) return;
            foreach (var it in added) Validate?.Invoke(it);
            int start = _inner.Count;
            _inner.AddRange(added);
            OnCountChanged();
            CollectionChanged?.Invoke(this, new NotifyCollectionChangedEventArgs(NotifyCollectionChangedAction.Add, (IList)added, start));
        }

        public virtual void Clear()
        {
            if (_inner.Count == 0) return;
            var old = ResetBehavior == ResetBehavior.Remove ? _inner.ToList() : null;
            _inner.Clear();
            OnCountChanged();
            if (old != null)
                CollectionChanged?.Invoke(this, new NotifyCollectionChangedEventArgs(NotifyCollectionChangedAction.Remove, (IList)old, 0));
            else
                CollectionChanged?.Invoke(this, new NotifyCollectionChangedEventArgs(NotifyCollectionChangedAction.Reset));
        }

        public bool Contains(T item) => _inner.Contains(item);
        public void CopyTo(T[] array, int arrayIndex) => _inner.CopyTo(array, arrayIndex);
        public int IndexOf(T item) => _inner.IndexOf(item);

        public virtual void Insert(int index, T item)
        {
            Validate?.Invoke(item);
            _inner.Insert(index, item);
            OnCountChanged();
            CollectionChanged?.Invoke(this, new NotifyCollectionChangedEventArgs(NotifyCollectionChangedAction.Add, item, index));
        }

        public virtual void InsertRange(int index, IEnumerable<T> items)
        {
            if (items is null) return;
            var added = items.ToList();
            if (added.Count == 0) return;
            foreach (var it in added) Validate?.Invoke(it);
            _inner.InsertRange(index, added);
            OnCountChanged();
            CollectionChanged?.Invoke(this, new NotifyCollectionChangedEventArgs(NotifyCollectionChangedAction.Add, (IList)added, index));
        }

        public void Move(int oldIndex, int newIndex)
        {
            var item = _inner[oldIndex];
            _inner.RemoveAt(oldIndex);
            _inner.Insert(newIndex, item);
            CollectionChanged?.Invoke(this, new NotifyCollectionChangedEventArgs(NotifyCollectionChangedAction.Move, item, newIndex, oldIndex));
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
            if (items is null) return;
            foreach (var it in items.ToList()) Remove(it);
        }

        public virtual void RemoveAt(int index)
        {
            var item = _inner[index];
            _inner.RemoveAt(index);
            OnCountChanged();
            CollectionChanged?.Invoke(this, new NotifyCollectionChangedEventArgs(NotifyCollectionChangedAction.Remove, item, index));
        }

        public virtual void RemoveRange(int index, int count)
        {
            var removed = _inner.GetRange(index, count);
            _inner.RemoveRange(index, count);
            OnCountChanged();
            CollectionChanged?.Invoke(this, new NotifyCollectionChangedEventArgs(NotifyCollectionChangedAction.Remove, (IList)removed, index));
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
            _propertyChanged?.Invoke(this, new PropertyChangedEventArgs("Item[]"));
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
        internal virtual BindingExpressionBase CreateExpression(AvaloniaObject target, AvaloniaProperty targetProperty)
            => new FerroBindingExpression(target, targetProperty, this);
    }

    public partial class ReflectionBinding
    {
        public ReflectionBinding() { }
        public ReflectionBinding(string path, BindingMode mode = BindingMode.Default) { Path = path; Mode = mode; }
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
    }

    public partial class TemplateBinding
    {
        public TemplateBinding() { }
        public TemplateBinding(AvaloniaProperty property) { Property = property; }
        public AvaloniaProperty? Property { get; set; }
        public IValueConverter? Converter { get; set; }
        public object? ConverterParameter { get; set; }
        public string? StringFormat { get; set; }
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

        internal override BindingExpressionBase CreateExpression(AvaloniaObject target, AvaloniaProperty targetProperty)
            => new FerroMultiBindingExpression(target, targetProperty, this);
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
        private readonly string _path;
        private readonly object? _explicitSource;
        private readonly string? _elementName;
        private readonly RelativeSource? _relativeSource;
        private readonly AvaloniaProperty? _templateProp;
        private readonly IValueConverter? _converter;
        private readonly object? _converterParam;
        private readonly string? _stringFormat;
        private readonly object? _fallbackValue;
        private readonly object? _targetNullValue;
        private readonly BindingMode _mode;
        private object? _currentSource;
        private INotifyPropertyChanged? _subscribedInpc;
        private AvaloniaObject? _subscribedAo;
        private bool _updating;
        private bool _disposed;

        public FerroBindingExpression(AvaloniaObject target, AvaloniaProperty targetProperty, BindingBase binding)
        {
            _target = target;
            _targetProperty = targetProperty;

            switch (binding)
            {
                case ReflectionBinding rb:
                    _path = rb.Path ?? string.Empty;
                    _explicitSource = rb.Source;
                    _elementName = rb.ElementName;
                    _relativeSource = rb.RelativeSource;
                    _converter = rb.Converter;
                    _converterParam = rb.ConverterParameter;
                    _stringFormat = rb.StringFormat;
                    _fallbackValue = rb.FallbackValue;
                    _targetNullValue = rb.TargetNullValue;
                    _mode = ResolveMode(rb.Mode, targetProperty);
                    _priority = rb.Priority;
                    break;
                case TemplateBinding tb:
                    _templateProp = tb.Property;
                    _path = tb.Property?.Name ?? string.Empty;
                    _relativeSource = new RelativeSource(RelativeSourceMode.TemplatedParent);
                    _converter = tb.Converter;
                    _converterParam = tb.ConverterParameter;
                    _stringFormat = tb.StringFormat;
                    _fallbackValue = AvaloniaProperty.UnsetValue;
                    _targetNullValue = AvaloniaProperty.UnsetValue;
                    _mode = BindingMode.OneWay;
                    _priority = BindingPriority.Template;
                    break;
                default:
                    _path = string.Empty;
                    _fallbackValue = AvaloniaProperty.UnsetValue;
                    _targetNullValue = AvaloniaProperty.UnsetValue;
                    _mode = BindingMode.OneWay;
                    break;
            }

            if (_target is StyledElement se)
                se.DataContextChanged += OnDataContextOrTreeChanged;
            if (_mode == BindingMode.TwoWay || _mode == BindingMode.OneWayToSource)
                _target.PropertyChanged += OnTargetPropertyChanged;

            ResolveAndUpdate();
        }

        private static BindingMode ResolveMode(BindingMode m, AvaloniaProperty prop)
        {
            if (m != BindingMode.Default) return m;
            var meta = prop.GetMetadata(prop.OwnerType).DefaultBindingMode;
            return meta == BindingMode.Default ? BindingMode.OneWay : meta;
        }

        private void OnDataContextOrTreeChanged(object? sender, EventArgs e) => ResolveAndUpdate();

        private void OnTargetPropertyChanged(object? sender, AvaloniaPropertyChangedEventArgs e)
        {
            if (_updating || _disposed || e.Property != _targetProperty) return;
            UpdateSource();
        }

        private object? ResolveSource()
        {
            if (_explicitSource != null) return _explicitSource;
            if (!string.IsNullOrEmpty(_elementName) && _target is StyledElement se)
            {
                var scope = se.FindNameScope();
                if (scope != null) return scope.Find(_elementName);
            }
            if (_relativeSource != null)
            {
                return _relativeSource.Mode switch
                {
                    RelativeSourceMode.Self => _target,
                    RelativeSourceMode.TemplatedParent => (_target as StyledElement)?.TemplatedParent,
                    RelativeSourceMode.DataContext => (_target as StyledElement)?.DataContext,
                    RelativeSourceMode.FindAncestor => FindAncestor(_target as ILogical, _relativeSource.AncestorType, _relativeSource.AncestorLevel),
                    _ => (_target as StyledElement)?.DataContext,
                };
            }
            return (_target as StyledElement)?.DataContext;
        }

        private static object? FindAncestor(ILogical? node, Type? ancestorType, int level)
        {
            int found = 0;
            for (var cur = node?.LogicalParent; cur != null; cur = cur.LogicalParent)
            {
                if (ancestorType == null || ancestorType.IsInstanceOfType(cur))
                {
                    found++;
                    if (found >= Math.Max(1, level)) return cur;
                }
            }
            return null;
        }

        private void Resubscribe(object? source)
        {
            if (ReferenceEquals(_currentSource, source)) return;
            UnsubscribeSource();
            _currentSource = source;
            if (source is INotifyPropertyChanged inpc)
            {
                _subscribedInpc = inpc;
                inpc.PropertyChanged += OnSourcePropertyChanged;
            }
            if (source is AvaloniaObject ao)
            {
                _subscribedAo = ao;
                ao.PropertyChanged += OnSourceAoPropertyChanged;
            }
        }

        private void UnsubscribeSource()
        {
            if (_subscribedInpc != null) { _subscribedInpc.PropertyChanged -= OnSourcePropertyChanged; _subscribedInpc = null; }
            if (_subscribedAo != null) { _subscribedAo.PropertyChanged -= OnSourceAoPropertyChanged; _subscribedAo = null; }
        }

        private void OnSourcePropertyChanged(object? sender, PropertyChangedEventArgs e)
        {
            if (string.IsNullOrEmpty(e.PropertyName) || string.IsNullOrEmpty(_path) || _path == "."
                || _path == e.PropertyName || _path.StartsWith(e.PropertyName + ".", StringComparison.Ordinal))
                UpdateTarget();
        }

        private void OnSourceAoPropertyChanged(object? sender, AvaloniaPropertyChangedEventArgs e)
        {
            if (string.IsNullOrEmpty(_path) || _path == "." || e.Property.Name == _path
                || (_templateProp != null && e.Property == _templateProp))
                UpdateTarget();
        }

        private void ResolveAndUpdate()
        {
            if (_disposed) return;
            Resubscribe(ResolveSource());
            if (_mode != BindingMode.OneWayToSource)
                UpdateTarget();
        }

        public override void UpdateTarget()
        {
            if (_disposed || _updating || _targetProperty == null) return;
            var src = ResolveSource();
            Resubscribe(src);

            bool ok = TryReadPath(src, _path, _templateProp, out var raw);
            if (!ok)
            {
                if (!ReferenceEquals(_fallbackValue, AvaloniaProperty.UnsetValue))
                    raw = _fallbackValue;
                else
                    return;
            }
            if (_converter != null)
                raw = _converter.Convert(raw, _targetProperty.PropertyType, _converterParam, CultureInfo.CurrentCulture);
            if (raw is null && !ReferenceEquals(_targetNullValue, AvaloniaProperty.UnsetValue))
                raw = _targetNullValue;
            if (!string.IsNullOrEmpty(_stringFormat))
                raw = _stringFormat.Contains('{') ? string.Format(CultureInfo.CurrentCulture, _stringFormat, raw) : string.Format(CultureInfo.CurrentCulture, "{0:" + _stringFormat + "}", raw);

            _updating = true;
            try { _target.SetValue(_targetProperty, raw, _priority); }
            finally { _updating = false; }
        }

        public override void UpdateSource()
        {
            if (_disposed || _updating || _targetProperty == null) return;
            var src = ResolveSource();
            if (src is null || string.IsNullOrEmpty(_path) || _path == ".") return;
            var val = _target.GetValue(_targetProperty);
            if (_converter != null)
                val = _converter.ConvertBack(val, typeof(object), _converterParam, CultureInfo.CurrentCulture);
            _updating = true;
            try { TryWritePath(src, _path, val); }
            finally { _updating = false; }
        }

        internal static bool TryReadPath(object? root, string path, AvaloniaProperty? directProp, out object? value)
        {
            value = null;
            if (root is null) return false;
            if (directProp != null && root is AvaloniaObject rao)
            {
                value = rao.GetValue(directProp);
                return true;
            }
            if (string.IsNullOrEmpty(path) || path == ".")
            {
                value = root;
                return true;
            }
            object? cur = root;
            foreach (var seg in path.Split('.', StringSplitOptions.RemoveEmptyEntries))
            {
                if (cur is null) return false;
                if (cur is AvaloniaObject ao)
                {
                    var ap = AvaloniaPropertyRegistry.Instance.FindRegistered(ao, seg);
                    if (ap != null) { cur = ao.GetValue(ap); continue; }
                }
                var pi = cur.GetType().GetProperty(seg, BindingFlags.Public | BindingFlags.Instance);
                if (pi != null) { cur = pi.GetValue(cur); continue; }
                var fi = cur.GetType().GetField(seg, BindingFlags.Public | BindingFlags.Instance);
                if (fi != null) { cur = fi.GetValue(cur); continue; }
                return false;
            }
            value = cur;
            return true;
        }

        private static void TryWritePath(object root, string path, object? value)
        {
            var segs = path.Split('.', StringSplitOptions.RemoveEmptyEntries);
            object? cur = root;
            for (int i = 0; i < segs.Length - 1; i++)
            {
                if (cur is null) return;
                cur = cur.GetType().GetProperty(segs[i], BindingFlags.Public | BindingFlags.Instance)?.GetValue(cur);
            }
            if (cur is null) return;
            var last = segs[^1];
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
            UnsubscribeSource();
            if (_target is StyledElement se) se.DataContextChanged -= OnDataContextOrTreeChanged;
            _target.PropertyChanged -= OnTargetPropertyChanged;
        }
    }

    internal sealed class FerroMultiBindingExpression : BindingExpressionBase
    {
        private readonly AvaloniaObject _target;
        private readonly MultiBinding _multi;
        private readonly List<object?> _values;
        private readonly HashSet<INotifyPropertyChanged> _inpcSubs = new();
        private bool _disposed;

        public FerroMultiBindingExpression(AvaloniaObject target, AvaloniaProperty targetProperty, MultiBinding multi)
        {
            _target = target;
            _targetProperty = targetProperty;
            _multi = multi;
            _priority = multi.Priority;
            _values = new List<object?>(new object?[multi.Bindings.Count]);

            if (target is StyledElement se)
                se.DataContextChanged += OnDataContextChanged;
            UpdateTarget();
        }

        private void OnDataContextChanged(object? sender, EventArgs e) => UpdateTarget();
        private void OnSourcePropertyChanged(object? sender, PropertyChangedEventArgs e) => UpdateTarget();

        private void SubscribeIfInpc(object? src)
        {
            if (src is INotifyPropertyChanged inpc && _inpcSubs.Add(inpc))
                inpc.PropertyChanged += OnSourcePropertyChanged;
        }

        public override void UpdateTarget()
        {
            if (_disposed) return;
            var dc = (_target as StyledElement)?.DataContext;
            SubscribeIfInpc(dc);
            for (int i = 0; i < _multi.Bindings.Count; i++)
            {
                var b = _multi.Bindings[i];
                if (b is ReflectionBinding rb)
                {
                    var src = rb.Source ?? dc;
                    SubscribeIfInpc(src);
                    if (FerroBindingExpression.TryReadPath(src, rb.Path, null, out var rv))
                        _values[i] = rv;
                    else
                        _values[i] = AvaloniaProperty.UnsetValue;
                }
                else
                {
                    _values[i] = AvaloniaProperty.UnsetValue;
                }
            }
            object? result = _multi.Converter != null
                ? _multi.Converter.Convert(_values, _targetProperty!.PropertyType, _multi.ConverterParameter, CultureInfo.CurrentCulture)
                : (!string.IsNullOrEmpty(_multi.StringFormat) ? string.Format(CultureInfo.CurrentCulture, _multi.StringFormat, _values.ToArray()) : _values.FirstOrDefault());
            if (!ReferenceEquals(result, AvaloniaProperty.UnsetValue) && !ReferenceEquals(result, BindingOperations.DoNothing))
                _target.SetValue(_targetProperty!, result, _priority);
        }

        public override void Dispose()
        {
            if (_disposed) return;
            _disposed = true;
            if (_target is StyledElement se)
                se.DataContextChanged -= OnDataContextChanged;
            foreach (var inpc in _inpcSubs)
                inpc.PropertyChanged -= OnSourcePropertyChanged;
            _inpcSubs.Clear();
        }
    }
}

namespace Avalonia.Data.Converters
{
    public partial class FuncValueConverter<TIn, TOut>
    {
        private readonly Func<TIn?, TOut> _convert;
        public FuncValueConverter(Func<TIn?, TOut> convert) { _convert = convert; }
        public object? Convert(object? value, Type targetType, object? parameter, CultureInfo culture)
            => _convert(value is TIn tin ? tin : default);
        public object? ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture)
            => BindingOperations.DoNothing;
    }

    public partial class FuncMultiValueConverter<TIn, TOut>
    {
        private readonly Func<IEnumerable<TIn?>, TOut> _convert;
        public FuncMultiValueConverter(Func<IEnumerable<TIn?>, TOut> convert) { _convert = convert; }
        public object? Convert(IList<object?> values, Type targetType, object? parameter, CultureInfo culture)
            => _convert(values.Select(v => v is TIn tin ? tin : default));
    }

    public static partial class ObjectConverters
    {
        public static readonly IValueConverter IsNull = new FuncValueConverter<object?, bool>(x => x is null);
        public static readonly IValueConverter IsNotNull = new FuncValueConverter<object?, bool>(x => x is not null);
        public static readonly IValueConverter Equal = new EqConverter(invert: false);
        public static readonly IValueConverter NotEqual = new EqConverter(invert: true);

        private sealed class EqConverter(bool invert) : IValueConverter
        {
            public object? Convert(object? value, Type targetType, object? parameter, CultureInfo culture) => invert ? !Equals(value, parameter) : Equals(value, parameter);
            public object? ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture) => BindingOperations.DoNothing;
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
        public static readonly IValueConverter Not = new FuncValueConverter<bool, bool>(x => !x);
    }
}
