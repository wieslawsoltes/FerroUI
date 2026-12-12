#nullable enable
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using Avalonia.Data;
using FerroUI.Avalonia.Interop;

namespace Avalonia
{
    internal sealed class FerroSubject<T> : IObservable<T>
    {
        private readonly List<IObserver<T>> _observers = new();

        public IDisposable Subscribe(IObserver<T> observer)
        {
            lock (_observers) _observers.Add(observer);
            return new Sub(this, observer);
        }

        public void OnNext(T value)
        {
            IObserver<T>[] snapshot;
            lock (_observers)
            {
                if (_observers.Count == 0) return;
                snapshot = _observers.ToArray();
            }
            foreach (var obs in snapshot) obs.OnNext(value);
        }

        private sealed class Sub(FerroSubject<T> owner, IObserver<T> obs) : IDisposable
        {
            public void Dispose() { lock (owner._observers) owner._observers.Remove(obs); }
        }
    }

    public abstract partial class AvaloniaProperty
    {
        private static int s_nextId;
        public static readonly object UnsetValue = UnsetValueType.Instance;

        internal int Id { get; private set; }
        internal long FerroPropertyId { get; private set; }
        internal FerroPropKind FerroKind { get; private set; }
        internal string _name = string.Empty;
        internal Type _ownerType = typeof(AvaloniaObject);
        internal Type _propertyType = typeof(object);
        internal bool _inherits;
        internal bool _isAttached;
        internal bool _isDirect;
        internal bool _isReadOnly;
        internal AvaloniaPropertyMetadata _defaultMetadata = new DirectPropertyMetadata<object?>();
        internal readonly ConcurrentDictionary<Type, AvaloniaPropertyMetadata> _metadataByType = new();
        internal readonly FerroSubject<AvaloniaPropertyChangedEventArgs> _changed = new();

        internal void InitCore(string name, Type ownerType, Type propertyType, AvaloniaPropertyMetadata metadata, bool inherits, bool isAttached, bool isDirect, bool isReadOnly)
        {
            Id = Interlocked.Increment(ref s_nextId);
            _name = name;
            _ownerType = ownerType;
            _propertyType = propertyType;
            _defaultMetadata = metadata;
            _inherits = inherits;
            _isAttached = isAttached;
            _isDirect = isDirect;
            _isReadOnly = isReadOnly;

            // Automatically bind this AvaloniaProperty to FerroUI's C ABI property ID & kind
            if (FerroIds.PropertyByName.TryGetValue($"{ownerType.Name}.{name}", out var entry)
                || FerroIds.PropertyByName.TryGetValue(name, out entry))
            {
                FerroPropertyId = entry.Id;
                FerroKind = entry.Kind;
            }
        }

        public string Name => _name;
        public Type OwnerType => _ownerType;
        public Type PropertyType => _propertyType;
        public bool Inherits => _inherits;
        public bool IsAttached => _isAttached;
        public bool IsDirect => _isDirect;
        public bool IsReadOnly => _isReadOnly;
        public IObservable<AvaloniaPropertyChangedEventArgs> Changed => _changed;

        public IndexerDescriptor Bind() => new() { Property = this };
        public bool Equals(AvaloniaProperty? other) => ReferenceEquals(this, other);
        public override bool Equals(object? obj) => ReferenceEquals(this, obj);
        public override int GetHashCode() => Id;
        public override string ToString() => $"{_ownerType.Name}.{_name}";

        public AvaloniaPropertyMetadata GetMetadata<T>() where T : AvaloniaObject => GetMetadata(typeof(T));
        public AvaloniaPropertyMetadata GetMetadata(AvaloniaObject owner) => GetMetadata(owner.GetType());
        public AvaloniaPropertyMetadata GetMetadata(Type type)
        {
            for (var t = type; t != null; t = t.BaseType)
            {
                if (_metadataByType.TryGetValue(t, out var m))
                    return m;
            }
            return _defaultMetadata;
        }

        public bool IsValidValue(object? value)
        {
            if (ReferenceEquals(value, UnsetValue)) return true;
            if (value is null) return !_propertyType.IsValueType || Nullable.GetUnderlyingType(_propertyType) != null;
            return _propertyType.IsInstanceOfType(value);
        }

        internal virtual object? GetDefaultValueUntyped(Type type) => _propertyType.IsValueType ? Activator.CreateInstance(_propertyType) : null;
        internal virtual void NotifyChanged(AvaloniaPropertyChangedEventArgs e) => _changed.OnNext(e);

        public static StyledProperty<TValue> Register<TOwner, TValue>(
            string name,
            TValue defaultValue = default!,
            bool inherits = false,
            BindingMode defaultBindingMode = BindingMode.OneWay,
            Func<TValue, bool>? validate = null,
            Func<AvaloniaObject, TValue, TValue>? coerce = null,
            bool enableDataValidation = false)
            where TOwner : AvaloniaObject
        {
            var meta = new StyledPropertyMetadata<TValue>(new Optional<TValue>(defaultValue), defaultBindingMode, coerce, enableDataValidation);
            var prop = new StyledProperty<TValue>();
            prop.InitStyled(name, typeof(TOwner), meta, inherits, isAttached: false, validate);
            AvaloniaPropertyRegistry.Instance.Register(typeof(TOwner), prop);
            return prop;
        }

        public static AttachedProperty<TValue> RegisterAttached<TOwner, THost, TValue>(
            string name,
            TValue defaultValue = default!,
            bool inherits = false,
            BindingMode defaultBindingMode = BindingMode.OneWay,
            Func<TValue, bool>? validate = null,
            Func<AvaloniaObject, TValue, TValue>? coerce = null)
            where THost : AvaloniaObject
        {
            return RegisterAttached<THost, TValue>(name, typeof(TOwner), defaultValue, inherits, defaultBindingMode, validate, coerce);
        }

        public static AttachedProperty<TValue> RegisterAttached<THost, TValue>(
            string name,
            Type ownerType,
            TValue defaultValue = default!,
            bool inherits = false,
            BindingMode defaultBindingMode = BindingMode.OneWay,
            Func<TValue, bool>? validate = null,
            Func<AvaloniaObject, TValue, TValue>? coerce = null)
            where THost : AvaloniaObject
        {
            var meta = new StyledPropertyMetadata<TValue>(new Optional<TValue>(defaultValue), defaultBindingMode, coerce, false);
            var prop = new AttachedProperty<TValue>();
            prop.InitStyled(name, ownerType, meta, inherits, isAttached: true, validate);
            AvaloniaPropertyRegistry.Instance.RegisterAttached(typeof(THost), prop);
            return prop;
        }

        public static DirectProperty<TOwner, TValue> RegisterDirect<TOwner, TValue>(
            string name,
            Func<TOwner, TValue> getter,
            Action<TOwner, TValue>? setter = null,
            TValue unsetValue = default!,
            BindingMode defaultBindingMode = BindingMode.OneWay,
            bool enableDataValidation = false)
            where TOwner : AvaloniaObject
        {
            var prop = new DirectProperty<TOwner, TValue>();
            prop.InitDirect(name, typeof(TOwner), getter, setter, unsetValue, defaultBindingMode, enableDataValidation);
            AvaloniaPropertyRegistry.Instance.Register(typeof(TOwner), prop);
            return prop;
        }

        public static bool operator ==(AvaloniaProperty? a, AvaloniaProperty? b) => ReferenceEquals(a, b);
        public static bool operator !=(AvaloniaProperty? a, AvaloniaProperty? b) => !ReferenceEquals(a, b);
        public static IndexerDescriptor operator !(AvaloniaProperty property) => new() { Property = property, Priority = BindingPriority.LocalValue };
        public static IndexerDescriptor operator ~(AvaloniaProperty property) => new() { Property = property, Priority = BindingPriority.Template };

        bool Avalonia.Data.Core.IPropertyInfo.CanGet => true;
        bool Avalonia.Data.Core.IPropertyInfo.CanSet => !IsReadOnly;
        object? Avalonia.Data.Core.IPropertyInfo.Get(object target) => target is AvaloniaObject ao ? ao.GetValue(this) : null;
        void Avalonia.Data.Core.IPropertyInfo.Set(object target, object? value) { if (target is AvaloniaObject ao) ao.SetValue(this, value); }
    }

    public abstract partial class AvaloniaProperty<TValue>
    {
        internal readonly FerroSubject<AvaloniaPropertyChangedEventArgs<TValue>> _typedChanged = new();
        public new IObservable<AvaloniaPropertyChangedEventArgs<TValue>> Changed => _typedChanged;

        internal override void NotifyChanged(AvaloniaPropertyChangedEventArgs e)
        {
            base.NotifyChanged(e);
            if (e is AvaloniaPropertyChangedEventArgs<TValue> te)
                _typedChanged.OnNext(te);
        }
    }

    public partial class AvaloniaPropertyMetadata
    {
        private BindingMode _defaultBindingMode;
        private bool? _enableDataValidation;
        public AvaloniaPropertyMetadata(BindingMode defaultBindingMode = BindingMode.Default, bool? enableDataValidation = null)
        {
            _defaultBindingMode = defaultBindingMode;
            _enableDataValidation = enableDataValidation;
        }
        public BindingMode DefaultBindingMode => _defaultBindingMode;
        public bool? EnableDataValidation => _enableDataValidation;
    }

    public partial class StyledPropertyMetadata<TValue>
    {
        private readonly Optional<TValue> _defaultValue;
        private readonly Func<AvaloniaObject, TValue, TValue>? _coerce;

        public StyledPropertyMetadata(
            Optional<TValue> defaultValue = default,
            BindingMode defaultBindingMode = BindingMode.Default,
            Func<AvaloniaObject, TValue, TValue>? coerce = null,
            bool enableDataValidation = false) : base(defaultBindingMode, enableDataValidation)
        {
            _defaultValue = defaultValue;
            _coerce = coerce;
        }

        public TValue DefaultValue => _defaultValue.GetValueOrDefault();
        public Func<AvaloniaObject, TValue, TValue>? CoerceValue => _coerce;
        object? IStyledPropertyMetadata.DefaultValue => DefaultValue;
    }

    public partial class StyledProperty<TValue>
    {
        private Func<TValue, bool>? _validate;

        internal void InitStyled(string name, Type ownerType, StyledPropertyMetadata<TValue> meta, bool inherits, bool isAttached, Func<TValue, bool>? validate)
        {
            _validate = validate;
            InitCore(name, ownerType, typeof(TValue), meta, inherits, isAttached, isDirect: false, isReadOnly: false);
        }

        public Func<TValue, bool>? ValidateValue => _validate;
        public TValue GetDefaultValue(AvaloniaObject owner) => GetDefaultValue(owner.GetType());
        public TValue GetDefaultValue(Type type) => GetMetadata(type).DefaultValue;
        public new StyledPropertyMetadata<TValue> GetMetadata(AvaloniaObject owner) => GetMetadata(owner.GetType());
        public new StyledPropertyMetadata<TValue> GetMetadata(Type type) => base.GetMetadata(type) as StyledPropertyMetadata<TValue> ?? (StyledPropertyMetadata<TValue>)_defaultMetadata;
        public TValue CoerceValue(AvaloniaObject instance, TValue baseValue)
        {
            var coerce = GetMetadata(instance).CoerceValue;
            return coerce != null ? coerce(instance, baseValue) : baseValue;
        }
        public void OverrideDefaultValue<T>(TValue defaultValue) where T : AvaloniaObject => OverrideDefaultValue(typeof(T), defaultValue);
        public void OverrideDefaultValue(Type type, TValue defaultValue) => OverrideMetadata(type, new StyledPropertyMetadata<TValue>(new Optional<TValue>(defaultValue)));
        public void OverrideMetadata<T>(StyledPropertyMetadata<TValue> metadata) where T : AvaloniaObject => OverrideMetadata(typeof(T), metadata);
        public void OverrideMetadata(Type type, StyledPropertyMetadata<TValue> metadata) => _metadataByType[type] = metadata;
        public StyledProperty<TValue> AddOwner<TOwner>(StyledPropertyMetadata<TValue>? metadata = null) where TOwner : AvaloniaObject
        {
            if (metadata != null) _metadataByType[typeof(TOwner)] = metadata;
            AvaloniaPropertyRegistry.Instance.Register(typeof(TOwner), this);
            return this;
        }
        internal override object? GetDefaultValueUntyped(Type type) => GetDefaultValue(type);
        public override string ToString() => $"{OwnerType.Name}.{Name}";
    }

    public sealed partial class AttachedProperty<TValue>
    {
        public new AttachedProperty<TValue> AddOwner<TOwner>(StyledPropertyMetadata<TValue>? metadata = null) where TOwner : AvaloniaObject
        {
            base.AddOwner<TOwner>(metadata);
            return this;
        }
    }

    public abstract partial class DirectPropertyBase<TValue>
    {
        internal Type _directOwner = typeof(AvaloniaObject);
        internal TValue _unsetValue = default!;
        public Type Owner => _directOwner;
        public TValue GetUnsetValue(Type type) => _unsetValue;
        public TValue GetUnsetValue(AvaloniaObject owner) => _unsetValue;
        internal abstract TValue InvokeGetter(AvaloniaObject instance);
        internal abstract void InvokeSetter(AvaloniaObject instance, TValue value);
        internal override object? GetDefaultValueUntyped(Type type) => _unsetValue;
    }

    public partial class DirectProperty<TOwner, TValue>
    {
        private Func<TOwner, TValue>? _getter;
        private Action<TOwner, TValue>? _setter;

        internal void InitDirect(string name, Type ownerType, Func<TOwner, TValue> getter, Action<TOwner, TValue>? setter, TValue unsetValue, BindingMode bindingMode, bool enableDataValidation)
        {
            _directOwner = ownerType;
            _getter = getter;
            _setter = setter;
            _unsetValue = unsetValue;
            InitCore(name, ownerType, typeof(TValue), new DirectPropertyMetadata<TValue>(unsetValue, bindingMode, enableDataValidation), inherits: false, isAttached: false, isDirect: true, isReadOnly: setter == null);
        }

        public Func<TOwner, TValue> Getter => _getter!;
        public Action<TOwner, TValue>? Setter => _setter;

        internal override TValue InvokeGetter(AvaloniaObject instance)
        {
            if (instance.TryGetDirectStoreValue<TValue>(this, out var stored))
                return stored;
            if (_getter != null && instance is TOwner o)
                return _getter(o);
            return _unsetValue;
        }

        internal override void InvokeSetter(AvaloniaObject instance, TValue value)
        {
            instance.SetDirectStoreValue(this, value);
            if (_setter != null && instance is TOwner o)
                _setter(o, value);
        }

        public DirectProperty<TNewOwner, TValue> AddOwner<TNewOwner>(
            Func<TNewOwner, TValue> getter,
            Action<TNewOwner, TValue>? setter = null,
            TValue unsetValue = default!,
            BindingMode defaultBindingMode = BindingMode.Default,
            bool enableDataValidation = false)
            where TNewOwner : AvaloniaObject
        {
            var dp = RegisterDirect(Name, getter, setter, unsetValue, defaultBindingMode, enableDataValidation);
            return dp;
        }
    }

    public partial class AvaloniaPropertyRegistry
    {
        private static readonly AvaloniaPropertyRegistry s_instance = new();
        private readonly ConcurrentDictionary<Type, List<AvaloniaProperty>> _registered = new();
        private readonly ConcurrentDictionary<Type, List<AvaloniaProperty>> _attached = new();
        private readonly ConcurrentDictionary<string, AvaloniaProperty> _byOwnerAndName = new(StringComparer.Ordinal);
        private readonly ConcurrentDictionary<string, AvaloniaProperty> _byName = new(StringComparer.Ordinal);

        public static AvaloniaPropertyRegistry Instance => s_instance;

        public void Register(Type type, AvaloniaProperty property)
        {
            var list = _registered.GetOrAdd(type, _ => new List<AvaloniaProperty>());
            lock (list)
            {
                if (!list.Contains(property)) list.Add(property);
            }
            _byOwnerAndName[$"{type.FullName}.{property.Name}"] = property;
            _byName.TryAdd(property.Name, property);
        }

        public void RegisterAttached(Type type, AvaloniaProperty property)
        {
            var list = _attached.GetOrAdd(type, _ => new List<AvaloniaProperty>());
            lock (list)
            {
                if (!list.Contains(property)) list.Add(property);
            }
            _byOwnerAndName[$"{property.OwnerType.FullName}.{property.Name}"] = property;
            _byName.TryAdd($"{property.OwnerType.Name}.{property.Name}", property);
        }

        public AvaloniaProperty? FindRegistered(AvaloniaObject o, string name) => FindRegistered(o.GetType(), name);
        public AvaloniaProperty? FindRegistered(Type type, string name)
        {
            for (var t = type; t != null; t = t.BaseType)
            {
                if (_byOwnerAndName.TryGetValue($"{t.FullName}.{name}", out var p))
                    return p;
                System.Runtime.CompilerServices.RuntimeHelpers.RunClassConstructor(t.TypeHandle);
                if (_byOwnerAndName.TryGetValue($"{t.FullName}.{name}", out p))
                    return p;
            }
            if (_byName.TryGetValue(name, out var byName))
                return byName;
            return null;
        }

        public IReadOnlyList<AvaloniaProperty> GetRegistered(AvaloniaObject o) => GetRegistered(o.GetType());
        public IReadOnlyList<AvaloniaProperty> GetRegistered(Type type)
        {
            var result = new List<AvaloniaProperty>();
            for (var t = type; t != null; t = t.BaseType)
            {
                if (_registered.TryGetValue(t, out var list))
                    lock (list) result.AddRange(list);
            }
            return result;
        }

        public IReadOnlyList<AvaloniaProperty> GetRegisteredAttached(Type type)
        {
            var result = new List<AvaloniaProperty>();
            for (var t = type; t != null; t = t.BaseType)
            {
                if (_attached.TryGetValue(t, out var list))
                    lock (list) result.AddRange(list);
            }
            return result;
        }

        public IReadOnlyList<AvaloniaProperty> GetRegisteredDirect(Type type) => GetRegistered(type).Where(p => p.IsDirect).ToList();
        public IReadOnlyList<AvaloniaProperty> GetRegisteredInherited(Type type) => GetRegistered(type).Where(p => p.Inherits).ToList();
        public bool IsRegistered(object o, AvaloniaProperty property) => IsRegistered(o.GetType(), property);
        public bool IsRegistered(Type type, AvaloniaProperty property) => GetRegistered(type).Contains(property) || GetRegisteredAttached(type).Contains(property);
    }

    public abstract partial class AvaloniaPropertyChangedEventArgs
    {
        private readonly AvaloniaObject _sender;
        private readonly BindingPriority _priority;

        public AvaloniaPropertyChangedEventArgs(AvaloniaObject sender, BindingPriority priority)
        {
            _sender = sender;
            _priority = priority;
        }

        public AvaloniaObject Sender => _sender;
        public BindingPriority Priority => _priority;
        public AvaloniaProperty Property => GetProperty();
        public object? OldValue => GetOldValue();
        public object? NewValue => GetNewValue();
    }

    public partial class AvaloniaPropertyChangedEventArgs<T>
    {
        private readonly AvaloniaProperty<T> _property;
        private readonly Optional<T> _oldValue;
        private readonly BindingValue<T> _newValue;

        public AvaloniaPropertyChangedEventArgs(AvaloniaObject sender, AvaloniaProperty<T> property, Optional<T> oldValue, BindingValue<T> newValue, BindingPriority priority)
            : base(sender, priority)
        {
            _property = property;
            _oldValue = oldValue;
            _newValue = newValue;
        }

        public new AvaloniaProperty<T> Property => _property;
        public new Optional<T> OldValue => _oldValue;
        public new BindingValue<T> NewValue => _newValue;
        protected override AvaloniaProperty GetProperty() => _property;
        protected override object? GetOldValue() => _oldValue.HasValue ? _oldValue.Value : AvaloniaProperty.UnsetValue;
        protected override object? GetNewValue() => _newValue.ToUntyped();
    }

    public static partial class AvaloniaPropertyChangedExtensions
    {
        public static T GetOldValue<T>(this AvaloniaPropertyChangedEventArgs e) =>
            e is AvaloniaPropertyChangedEventArgs<T> te ? te.OldValue.GetValueOrDefault() : (e.OldValue is T v ? v : default!);
        public static T GetNewValue<T>(this AvaloniaPropertyChangedEventArgs e) =>
            e is AvaloniaPropertyChangedEventArgs<T> te ? te.NewValue.GetValueOrDefault() : (e.NewValue is T v ? v : default!);
        public static (T oldValue, T newValue) GetOldAndNewValue<T>(this AvaloniaPropertyChangedEventArgs e) =>
            (e.GetOldValue<T>(), e.GetNewValue<T>());
    }
}
