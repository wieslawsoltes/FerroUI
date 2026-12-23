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
        private readonly Lock _lock = new();
        private volatile IObserver<T>[] _snapshot = Array.Empty<IObserver<T>>();

        public IDisposable Subscribe(IObserver<T> observer)
        {
            lock (_lock)
            {
                var cur = _snapshot;
                var next = new IObserver<T>[cur.Length + 1];
                Array.Copy(cur, next, cur.Length);
                next[cur.Length] = observer;
                _snapshot = next;
            }
            return new Sub(this, observer);
        }

        [System.Runtime.CompilerServices.MethodImpl(System.Runtime.CompilerServices.MethodImplOptions.AggressiveInlining)]
        public void OnNext(T value)
        {
            var snap = _snapshot;
            if (snap.Length == 0) return;
            for (int i = 0; i < snap.Length; i++)
                snap[i].OnNext(value);
        }

        private void Unsubscribe(IObserver<T> obs)
        {
            lock (_lock)
            {
                var cur = _snapshot;
                int idx = Array.IndexOf(cur, obs);
                if (idx < 0) return;
                if (cur.Length == 1)
                {
                    _snapshot = Array.Empty<IObserver<T>>();
                    return;
                }
                var next = new IObserver<T>[cur.Length - 1];
                if (idx > 0) Array.Copy(cur, 0, next, 0, idx);
                if (idx < cur.Length - 1) Array.Copy(cur, idx + 1, next, idx, cur.Length - idx - 1);
                _snapshot = next;
            }
        }

        private sealed class Sub(FerroSubject<T> owner, IObserver<T> obs) : IDisposable
        {
            public void Dispose() => owner.Unsubscribe(obs);
        }
    }

    internal enum FerroFastSyncKind : byte
    {
        Generic = 0,
        Brush = 1,
        Thickness = 2,
        CornerRadius = 3,
        BoxShadow = 4,
        RenderTransform = 5,
        TextTrimming = 6,
        GridRow = 7,
        GridColumn = 8,
        GridRowSpan = 9,
        GridColumnSpan = 10,
        CanvasLeft = 11,
        CanvasTop = 12,
        ImageSource = 13,
        ScrollOffset = 14,
        PathData = 15,
        StrokeLineCap = 16,
    }

    public abstract partial class AvaloniaProperty
    {
        private static int s_nextId;
        private static int s_nextInheritedBit;
        internal static readonly AvaloniaProperty?[] s_inheritedByBit = new AvaloniaProperty?[64];
        private static volatile bool s_hasOverflowInherited;
        internal static bool HasOverflowInherited => s_hasOverflowInherited;

        public static readonly object UnsetValue = UnsetValueType.Instance;

        internal int Id { get; private set; }
        internal ulong InheritedBit { get; private set; }
        internal long FerroPropertyId { get; private set; }
        internal FerroPropKind FerroKind { get; private set; }
        internal FerroFastSyncKind FastSyncKind { get; private set; }
        internal int FastSlot { get; private set; }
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
            _inherits = inherits || IsAuthenticInheritedProperty(name);
            if (_inherits)
            {
                int bitIdx = Interlocked.Increment(ref s_nextInheritedBit) - 1;
                if ((uint)bitIdx < 64u)
                {
                    InheritedBit = 1UL << bitIdx;
                    Volatile.Write(ref s_inheritedByBit[bitIdx], this);
                }
                else
                {
                    s_hasOverflowInherited = true;
                }
            }
            _isAttached = isAttached;
            _isDirect = isDirect;
            _isReadOnly = isReadOnly;

            // Precompute fast native sync route once per static property registration (zero per-SetValue string checks)
            (FastSyncKind, FastSlot) = ResolveFastSync(ownerType.Name, name, propertyType);

            // Automatically bind this AvaloniaProperty to FerroUI's C ABI property ID & kind
            if (FerroIds.PropertyByName.TryGetValue($"{ownerType.Name}.{name}", out var entry)
                || FerroIds.PropertyByName.TryGetValue(name, out entry))
            {
                FerroPropertyId = entry.Id;
                FerroKind = entry.Kind;
            }
        }

        private static bool IsAuthenticInheritedProperty(string name) => name switch
        {
            "FontFamily" or "FontSize" or "FontWeight" or "FontStyle" or "FontStretch"
                or "Foreground" or "FlowDirection" or "DataContext"
                or "LetterSpacing" or "LineHeight" => true,
            _ => false,
        };

        private static (FerroFastSyncKind Kind, int Slot) ResolveFastSync(string ownerName, string name, Type propType)
        {
            return name switch
            {
                "Background" => (FerroFastSyncKind.Brush, FerroNative.BrushBackground),
                "Foreground" => (FerroFastSyncKind.Brush, FerroNative.BrushForeground),
                "BorderBrush" => (FerroFastSyncKind.Brush, FerroNative.BrushBorder),
                "Stroke" => (FerroFastSyncKind.Brush, FerroNative.BrushStroke),
                "Fill" => (FerroFastSyncKind.Brush, FerroNative.BrushFill),
                "Margin" => (FerroFastSyncKind.Thickness, FerroNative.ThicknessMargin),
                "Padding" => (FerroFastSyncKind.Thickness, FerroNative.ThicknessPadding),
                "BorderThickness" => (FerroFastSyncKind.Thickness, FerroNative.ThicknessBorder),
                "CornerRadius" => (FerroFastSyncKind.CornerRadius, 0),
                "BoxShadow" => (FerroFastSyncKind.BoxShadow, 0),
                "RenderTransform" => (FerroFastSyncKind.RenderTransform, 0),
                "TextTrimming" => (FerroFastSyncKind.TextTrimming, 0),
                "Row" when ownerName == "Grid" => (FerroFastSyncKind.GridRow, 0),
                "Column" when ownerName == "Grid" => (FerroFastSyncKind.GridColumn, 0),
                "RowSpan" when ownerName == "Grid" => (FerroFastSyncKind.GridRowSpan, 0),
                "ColumnSpan" when ownerName == "Grid" => (FerroFastSyncKind.GridColumnSpan, 0),
                "Left" when ownerName == "Canvas" => (FerroFastSyncKind.CanvasLeft, 0),
                "Top" when ownerName == "Canvas" => (FerroFastSyncKind.CanvasTop, 0),
                "Source" when ownerName == "Image" => (FerroFastSyncKind.ImageSource, 0),
                "Offset" when ownerName == "ScrollViewer" => (FerroFastSyncKind.ScrollOffset, 0),
                "Data" when ownerName == "Path" => (FerroFastSyncKind.PathData, 0),
                "StrokeLineCap" => (FerroFastSyncKind.StrokeLineCap, 0),
                _ => (FerroFastSyncKind.Generic, 0),
            };
        }

        internal static bool TryGetAuthenticDefault<TValue>(Type ownerType, string name, out TValue value)
        {
            if (typeof(TValue) == typeof(bool))
            {
                if (name is "IsVisible" or "IsEnabled" or "IsHitTestVisible" or "CanResize" or "ShowInTaskbar" or "IsTabStop" or "LastChildFill")
                {
                    bool b = true;
                    value = System.Runtime.CompilerServices.Unsafe.As<bool, TValue>(ref b);
                    return true;
                }
            }
            else if (typeof(TValue) == typeof(Layout.Orientation) && name == "Orientation")
            {
                if (ownerType.Name is "StackPanel" or "VirtualizingStackPanel" or "ReversibleStackPanel" or "ScrollBar")
                {
                    var o = Layout.Orientation.Vertical;
                    value = System.Runtime.CompilerServices.Unsafe.As<Layout.Orientation, TValue>(ref o);
                    return true;
                }
            }
            else if (typeof(TValue) == typeof(double))
            {
                double d;
                switch (name)
                {
                    case "Opacity":
                    case "ScaleX":
                    case "ScaleY":
                        d = 1.0;
                        value = System.Runtime.CompilerServices.Unsafe.As<double, TValue>(ref d);
                        return true;
                    case "Width":
                    case "Height":
                    case "LineHeight":
                    case "BaselineOffset":
                    case "Left":
                    case "Top":
                    case "Right":
                    case "Bottom":
                        d = double.NaN;
                        value = System.Runtime.CompilerServices.Unsafe.As<double, TValue>(ref d);
                        return true;
                    case "MaxWidth":
                    case "MaxHeight":
                        d = double.PositiveInfinity;
                        value = System.Runtime.CompilerServices.Unsafe.As<double, TValue>(ref d);
                        return true;
                    case "FontSize":
                        d = 12.0;
                        value = System.Runtime.CompilerServices.Unsafe.As<double, TValue>(ref d);
                        return true;
                    case "StrokeThickness":
                        d = 0.0;
                        value = System.Runtime.CompilerServices.Unsafe.As<double, TValue>(ref d);
                        return true;
                }
            }
            else if (typeof(TValue) == typeof(int))
            {
                if (name is "RowSpan" or "ColumnSpan")
                {
                    int one = 1;
                    value = System.Runtime.CompilerServices.Unsafe.As<int, TValue>(ref one);
                    return true;
                }
            }
            else if (typeof(TValue) == typeof(Media.FontWeight) && name == "FontWeight")
            {
                var fw = Media.FontWeight.Normal;
                value = System.Runtime.CompilerServices.Unsafe.As<Media.FontWeight, TValue>(ref fw);
                return true;
            }
            else if (typeof(TValue) == typeof(Media.FontFamily) && name == "FontFamily")
            {
                object ff = Media.FontFamily.Default;
                value = (TValue)ff;
                return true;
            }
            else if (typeof(TValue) == typeof(RelativePoint) && name == "RenderTransformOrigin")
            {
                var rp = RelativePoint.Center;
                value = System.Runtime.CompilerServices.Unsafe.As<RelativePoint, TValue>(ref rp);
                return true;
            }
            else if (typeof(TValue) == typeof(Media.TextTrimming) && name == "TextTrimming")
            {
                object tt = Media.TextTrimming.None;
                value = (TValue)tt;
                return true;
            }
            else if (typeof(TValue) == typeof(Media.Stretch) && name == "Stretch"
                && (ownerType.Name == "Image" || ownerType.Name == "Viewbox"))
            {
                var st = Media.Stretch.Uniform;
                value = System.Runtime.CompilerServices.Unsafe.As<Media.Stretch, TValue>(ref st);
                return true;
            }
            value = default!;
            return false;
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
            if (_metadataByType.IsEmpty) return _defaultMetadata;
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
        internal virtual object? CoerceAndValidateUntyped(AvaloniaObject instance, object? value) => value;
        internal virtual AvaloniaPropertyChangedEventArgs CreateChangedEventArgs(AvaloniaObject sender, object? oldValue, object? newValue, BindingPriority priority)
            => new AvaloniaObject.UntypedPropertyChangedEventArgs(sender, this, oldValue, newValue, priority);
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
            if (EqualityComparer<TValue>.Default.Equals(defaultValue, default!)
                && TryGetAuthenticDefault<TValue>(typeof(TOwner), name, out var authentic))
            {
                defaultValue = authentic;
            }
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
            if (EqualityComparer<TValue>.Default.Equals(defaultValue, default!)
                && TryGetAuthenticDefault<TValue>(ownerType, name, out var authentic))
            {
                defaultValue = authentic;
            }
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

        internal override AvaloniaPropertyChangedEventArgs CreateChangedEventArgs(AvaloniaObject sender, object? oldValue, object? newValue, BindingPriority priority)
        {
            var oldOpt = ReferenceEquals(oldValue, UnsetValue)
                ? Optional<TValue>.Empty
                : (oldValue is TValue ov ? new Optional<TValue>(ov) : (oldValue is null ? new Optional<TValue>(default!) : Optional<TValue>.Empty));
            var newVal = ReferenceEquals(newValue, UnsetValue)
                ? BindingValue<TValue>.Unset
                : (newValue is TValue nv ? new BindingValue<TValue>(nv) : (newValue is null ? new BindingValue<TValue>(default!) : BindingValue<TValue>.Unset));
            return new AvaloniaPropertyChangedEventArgs<TValue>(sender, this, oldOpt, newVal, priority);
        }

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

        public virtual void Merge(AvaloniaPropertyMetadata baseMetadata, AvaloniaProperty property)
        {
            if (_defaultBindingMode == BindingMode.Default)
                _defaultBindingMode = baseMetadata._defaultBindingMode;
            if (_enableDataValidation is null)
                _enableDataValidation = baseMetadata._enableDataValidation;
        }
    }

    public partial class StyledPropertyMetadata<TValue>
    {
        private Optional<TValue> _defaultValue;
        private Func<AvaloniaObject, TValue, TValue>? _coerce;

        public StyledPropertyMetadata(
            Optional<TValue> defaultValue = default,
            BindingMode defaultBindingMode = BindingMode.Default,
            Func<AvaloniaObject, TValue, TValue>? coerce = null,
            bool? enableDataValidation = null) : base(defaultBindingMode, enableDataValidation)
        {
            _defaultValue = defaultValue;
            _coerce = coerce;
        }

        public StyledPropertyMetadata(
            Optional<TValue> defaultValue,
            BindingMode defaultBindingMode,
            Func<AvaloniaObject, TValue, TValue>? coerce,
            bool enableDataValidation) : base(defaultBindingMode, enableDataValidation)
        {
            _defaultValue = defaultValue;
            _coerce = coerce;
        }

        public TValue DefaultValue => _defaultValue.GetValueOrDefault();
        public Func<AvaloniaObject, TValue, TValue>? CoerceValue => _coerce;
        object? IStyledPropertyMetadata.DefaultValue => DefaultValue;

        public override void Merge(AvaloniaPropertyMetadata baseMetadata, AvaloniaProperty property)
        {
            base.Merge(baseMetadata, property);
            if (baseMetadata is StyledPropertyMetadata<TValue> bm)
            {
                if (!_defaultValue.HasValue)
                    _defaultValue = bm._defaultValue;
                if (_coerce is null)
                    _coerce = bm._coerce;
            }
        }
    }

    public partial class DirectPropertyMetadata<TValue>
    {
        private TValue _unsetValue;
        private readonly bool _hasUnsetValue;

        public DirectPropertyMetadata(TValue unsetValue = default!, BindingMode defaultBindingMode = BindingMode.Default, bool? enableDataValidation = null)
            : base(defaultBindingMode, enableDataValidation)
        {
            _unsetValue = unsetValue;
            _hasUnsetValue = !EqualityComparer<TValue>.Default.Equals(unsetValue, default!);
        }

        protected internal DirectPropertyMetadata() : base(BindingMode.Default, null)
        {
            _unsetValue = default!;
        }

        public TValue UnsetValue => _unsetValue;
        object? IDirectPropertyMetadata.UnsetValue => _unsetValue;

        public override AvaloniaPropertyMetadata GenerateTypeSafeMetadata()
            => new DirectPropertyMetadata<TValue>(_unsetValue, DefaultBindingMode, EnableDataValidation);

        public override void Merge(AvaloniaPropertyMetadata baseMetadata, AvaloniaProperty property)
        {
            base.Merge(baseMetadata, property);
            if (baseMetadata is DirectPropertyMetadata<TValue> bm && !_hasUnsetValue)
                _unsetValue = bm._unsetValue;
        }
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
        internal override object? CoerceAndValidateUntyped(AvaloniaObject instance, object? value)
        {
            var typed = value is TValue tv ? tv : default!;
            var coerced = CoerceValue(instance, typed);
            if (_validate != null && !_validate(coerced))
                throw new ArgumentException($"Invalid value '{coerced}' for property {Name}.");
            return coerced;
        }
        public void OverrideDefaultValue<T>(TValue defaultValue) where T : AvaloniaObject => OverrideDefaultValue(typeof(T), defaultValue);
        public void OverrideDefaultValue(Type type, TValue defaultValue) => OverrideMetadata(type, new StyledPropertyMetadata<TValue>(new Optional<TValue>(defaultValue)));
        public void OverrideMetadata<T>(StyledPropertyMetadata<TValue> metadata) where T : AvaloniaObject => OverrideMetadata(typeof(T), metadata);
        public void OverrideMetadata(Type type, StyledPropertyMetadata<TValue> metadata)
        {
            var baseMeta = GetMetadata(type.BaseType ?? typeof(AvaloniaObject));
            metadata.Merge(baseMeta, this);
            _metadataByType[type] = metadata;
        }
        public StyledProperty<TValue> AddOwner<TOwner>(StyledPropertyMetadata<TValue>? metadata = null) where TOwner : AvaloniaObject
        {
            if (metadata != null) OverrideMetadata(typeof(TOwner), metadata);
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
        public TValue GetUnsetValue(Type type) => GetMetadata(type).UnsetValue;
        public TValue GetUnsetValue(AvaloniaObject owner) => GetMetadata(owner).UnsetValue;
        public new DirectPropertyMetadata<TValue> GetMetadata(AvaloniaObject owner) => GetMetadata(owner.GetType());
        public new DirectPropertyMetadata<TValue> GetMetadata(Type type) => base.GetMetadata(type) as DirectPropertyMetadata<TValue> ?? (DirectPropertyMetadata<TValue>)_defaultMetadata;
        public void OverrideMetadata<T>(DirectPropertyMetadata<TValue> metadata) where T : AvaloniaObject => OverrideMetadata(typeof(T), metadata);
        public void OverrideMetadata(Type type, DirectPropertyMetadata<TValue> metadata)
        {
            if (metadata is null) throw new ArgumentNullException(nameof(metadata));
            if (type is null) throw new ArgumentNullException(nameof(type));
            if (_metadataByType.ContainsKey(type))
                throw new InvalidOperationException($"Metadata is already set for {Name} on {type}.");
            var baseMeta = GetMetadata(type.BaseType ?? typeof(AvaloniaObject));
            metadata.Merge(baseMeta, this);
            _metadataByType[type] = metadata;
        }
        internal abstract TValue InvokeGetter(AvaloniaObject instance);
        internal abstract void InvokeSetter(AvaloniaObject instance, TValue value);
        internal override object? GetDefaultValueUntyped(Type type) => GetUnsetValue(type);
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
            if (_setter != null && _getter != null && instance is TOwner owned)
                return _getter(owned);
            if (instance.TryGetDirectStoreValue<TValue>(this, out var stored))
                return stored;
            if (_getter != null && instance is TOwner o)
                return _getter(o);
            return GetUnsetValue(instance);
        }

        internal override void InvokeSetter(AvaloniaObject instance, TValue value)
        {
            if (_setter != null && instance is TOwner o)
            {
                _setter(o, value);
                return;
            }
            instance.SetDirectStoreValue(this, value);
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
        private readonly ConcurrentDictionary<int, AvaloniaProperty> _allInherited = new();
        private volatile AvaloniaProperty[] _allInheritedSnapshot = Array.Empty<AvaloniaProperty>();

        public static AvaloniaPropertyRegistry Instance => s_instance;

        internal AvaloniaProperty[] GetAllInheritedProperties() => _allInheritedSnapshot;

        private void TrackInherited(AvaloniaProperty property)
        {
            if (property.Inherits && _allInherited.TryAdd(property.Id, property))
                _allInheritedSnapshot = _allInherited.Values.ToArray();
        }

        public void Register(Type type, AvaloniaProperty property)
        {
            var list = _registered.GetOrAdd(type, _ => new List<AvaloniaProperty>());
            lock (list)
            {
                if (!list.Contains(property)) list.Add(property);
            }
            _byOwnerAndName[$"{type.FullName}.{property.Name}"] = property;
            _byName.TryAdd(property.Name, property);
            TrackInherited(property);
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
            TrackInherited(property);
        }

        public AvaloniaProperty? FindRegistered(AvaloniaObject o, string name) => FindRegistered(o.GetType(), name);
        public AvaloniaProperty? FindRegistered(Type type, string name)
        {
            if (type is null || string.IsNullOrEmpty(name)) return null;
            for (var t = type; t != null; t = t.BaseType)
            {
                if (_byOwnerAndName.TryGetValue($"{t.FullName}.{name}", out var p))
                    return p;
                System.Runtime.CompilerServices.RuntimeHelpers.RunClassConstructor(t.TypeHandle);
                if (_byOwnerAndName.TryGetValue($"{t.FullName}.{name}", out p))
                    return p;
            }
            // Check qualified attached property name (e.g. "Grid.Row") if caller passed one
            if (name.IndexOf('.') >= 0 && _byName.TryGetValue(name, out var qualified))
                return qualified;
            return null;
        }

        public IReadOnlyList<AvaloniaProperty> GetRegistered(AvaloniaObject o) => GetRegistered(o.GetType());
        public IReadOnlyList<AvaloniaProperty> GetRegistered(Type type)
        {
            var result = new List<AvaloniaProperty>();
            var seen = new HashSet<int>();
            for (var t = type; t != null; t = t.BaseType)
            {
                System.Runtime.CompilerServices.RuntimeHelpers.RunClassConstructor(t.TypeHandle);
                if (_registered.TryGetValue(t, out var list))
                {
                    lock (list)
                    {
                        for (int i = 0; i < list.Count; i++)
                        {
                            if (seen.Add(list[i].Id))
                                result.Add(list[i]);
                        }
                    }
                }
            }
            return result;
        }

        public IReadOnlyList<AvaloniaProperty> GetRegisteredAttached(Type type)
        {
            var result = new List<AvaloniaProperty>();
            var seen = new HashSet<int>();
            for (var t = type; t != null; t = t.BaseType)
            {
                System.Runtime.CompilerServices.RuntimeHelpers.RunClassConstructor(t.TypeHandle);
                if (_attached.TryGetValue(t, out var list))
                {
                    lock (list)
                    {
                        for (int i = 0; i < list.Count; i++)
                        {
                            if (seen.Add(list[i].Id))
                                result.Add(list[i]);
                        }
                    }
                }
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
