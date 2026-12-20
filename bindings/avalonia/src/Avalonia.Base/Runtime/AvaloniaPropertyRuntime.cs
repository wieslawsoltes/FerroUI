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

        public bool HasObservers => _snapshot.Length != 0;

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

    /// <summary>The assemblies of this package: what they declare is a member of FerroUI.</summary>
    internal static class OwnAssemblies
    {
        private static readonly HashSet<string> s_names = new(StringComparer.Ordinal)
        {
            "Avalonia.Base", "Avalonia.Controls", "Avalonia.Controls.ColorPicker", "Avalonia.Dialogs", "Avalonia.Markup", "Avalonia.Markup.Xaml",
            "Avalonia.Themes.Fluent", "Avalonia.Themes.Simple", "Avalonia.Desktop", "Avalonia.Headless",
        };

        private static readonly ConcurrentDictionary<System.Reflection.Assembly, bool> s_known = new();

        public static bool Contains(Type type) => s_known.GetOrAdd(type.Assembly, static a => s_names.Contains(a.GetName().Name ?? string.Empty));
    }

    public abstract partial class AvaloniaProperty
    {
        private static int s_nextId;

        public static readonly object UnsetValue = UnsetValueType.Instance;

        internal int Id { get; private set; }
        /// <summary>The properties a class of an application gives another default: FerroUI has the one of its own class.</summary>
        private protected static readonly ConcurrentDictionary<Type, ConcurrentBag<AvaloniaProperty>> s_defaults = new();

        /// <summary>Gives a new element the defaults of its class of .NET.</summary>
        internal static void SendDefaults(AvaloniaObject element, Type type)
        {
            if (s_defaults.IsEmpty || OwnAssemblies.Contains(type)) return;
            SendDefaults(element, type.BaseType!);
            if (!s_defaults.TryGetValue(type, out var properties)) return;
            foreach (var property in properties)
                if (property.Slot.Kind is 0 or 1 && !element.IsSet(property)) element.SendDefault(property, property.GetDefaultValueUntyped(type));
        }

        internal long FerroPropertyId { get; private set; }
        internal FerroPropKind FerroKind { get; private set; }

        private protected FerroSlotProperty _slot;
        private static readonly List<AvaloniaProperty?> s_byNumber = [null];

        /// <summary>The property of FerroUI that has the values: the one of the same name where its values have a form both sides know, else one
        /// of its own.</summary>
        internal ref readonly FerroSlotProperty Slot
        {
            [System.Runtime.CompilerServices.MethodImpl(System.Runtime.CompilerServices.MethodImplOptions.AggressiveInlining)]
            get
            {
                if (_slot.Address == 0) FindSlot();
                return ref _slot;
            }
        }

        /// <summary>FerroUI has another property of this name, which gets each value too.</summary>
        internal bool NeedsSync { get; private set; }

        internal static AvaloniaProperty OfNumber(int number) => s_byNumber[number]!;

        private void FindSlot()
        {
            if (_isDirect) throw new InvalidOperationException($"{this} is a direct property: its object has the value.");
            var slot = FerroPropertyId > 0 ? FerroSlots.Property(_ownerType.Name, _name) : default;
            if (slot.Kind == 0 || !IsSlotKind(slot.Kind))
            {
                slot = RegisterSlot();
                NeedsSync = FerroPropertyId > 0;
            }
            if (slot.Address == 0) throw new InvalidOperationException($"FerroUI has no place for the values of {this}.");
            _slot = slot;
            while (s_byNumber.Count <= Id) s_byNumber.Add(null);
            s_byNumber[Id] = this;
            FerroSlots.Name(slot.Address, Id);
            SendCoercion(_ownerType);
            foreach (var type in _metadataByType.Keys) SendCoercion(type);
            foreach (var type in s_defaults.Keys) SendDefault(type);
        }

        private protected virtual FerroSlotProperty RegisterSlot() => default;

        /// <summary>Gives FerroUI the default a class of an application has for this property.</summary>
        internal virtual void SendDefault(Type type) { }
        /// <summary>Has FerroUI ask this property what a value is coerced to, for a class that coerces.</summary>
        private protected virtual void SendCoercion(Type type) { }

        /// <summary>Whether the values have the form in memory the kind stands for.</summary>
        private protected virtual bool IsSlotKind(uint kind) => false;

        // What is called with a property whose type of values is not known.
        internal abstract object? RouteGetValue(AvaloniaObject target);
        internal virtual object? RouteGetBaseValue(AvaloniaObject target) => UnsetValue;
        internal abstract IDisposable? RouteSetValue(AvaloniaObject target, object? value, BindingPriority priority);
        internal abstract void RouteSetCurrentValue(AvaloniaObject target, object? value);
        internal abstract void RouteClearValue(AvaloniaObject target);
        internal abstract IDisposable RouteBind(AvaloniaObject target, IObservable<object?> source, BindingPriority priority);
        internal virtual void ValueChanged(AvaloniaObject target, BindingPriority priority, int flags, nint values) { }
        internal virtual bool Coerce(AvaloniaObject target, nint value) => false;

        /// <summary>Writes a value for FerroUI, which is to have it apart from an object, and gives its kind. <paramref name="holder"/> keeps what is an object.</summary>
        internal virtual unsafe uint WriteGiven(AvaloniaObject holder, object? value, void* room)
        {
            *(FerroObjectForm*)room = holder.KeepValue(value);
            return FerroSlots.Object;
        }

        /// <summary>What selectors watch in place of a property .NET keeps: a number that another value moves.</summary>
        private FerroSlotProperty _watched;
        private static int s_changes;

        internal unsafe nint Watched
        {
            get
            {
                int none = 0;
                if (IsDirect && _watched.Address == 0) _watched = FerroSlots.Register(Name, 0, 4, &none, false);
                return IsDirect ? _watched.Address : Slot.Address;
            }
        }

        internal unsafe void TellSelectors(nint target)
        {
            if (_watched.Address == 0 || target == 0) return;
            int change = ++s_changes;
            FerroNative.Check(FerroSlots.Write(target, _watched.Address, 4, &change, false));
        }

        /// <summary>A value of any type as one this property takes.</summary>
        private protected object? Taken(object? value)
        {
            if (IsValidValue(value)) return value;
            if (AvaloniaObject.TryConvertForSetValue(value, _propertyType, out var converted)) return converted;
            throw new ArgumentException($"Invalid value for Property '{Name}': '{value}' ({value?.GetType().FullName ?? "(null)"})");
        }

        /// <summary>Whether a value can be an element of the tree.</summary>
        internal bool HoldsElement { get; private set; }
        internal FerroFastSyncKind FastSyncKind { get; private set; }
        internal int FastSlot { get; private set; }

        /// <summary>Whether it says if an element has a style class (<c>Classes.name</c> of markup).</summary>
        internal bool IsClass { get; private set; }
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
            IsClass = name.StartsWith("Classes.", StringComparison.Ordinal);
            _ownerType = ownerType;
            _propertyType = propertyType;
            _defaultMetadata = metadata;
            _inherits = inherits;
            _isAttached = isAttached;
            _isDirect = isDirect;
            _isReadOnly = isReadOnly;

            // Precompute fast native sync route once per static property registration (zero per-SetValue string checks)
            if (OwnAssemblies.Contains(ownerType)) (FastSyncKind, FastSlot) = ResolveFastSync(ownerType.Name, name, propertyType);

            // The property of FerroUI behind it, if any. One an application or a library registers has none: that a
            // property of FerroUI has the same name means nothing.
            if (OwnAssemblies.Contains(ownerType)
                && (FerroIds.PropertyByName.TryGetValue($"{ownerType.Name}.{name}", out var entry) || FerroIds.PropertyByName.TryGetValue(name, out entry)))
            {
                FerroPropertyId = entry.Id;
                FerroKind = entry.Kind;
                HoldsElement = !inherits && (propertyType == typeof(object) || typeof(Visual).IsAssignableFrom(propertyType));
            }
            if (s_ownDefaults.TryGetValue(ownerType.Assembly, out var own) && own.Properties.Contains($"{ownerType.FullName}.{name}"))
            {
                _ownDefaults = own.Find;
                _hasOwnMetadata = true;
            }
        }

        private static readonly ConcurrentDictionary<System.Reflection.Assembly, (HashSet<string> Properties, Func<string, string, object?> Find)> s_ownDefaults = new();
        private Func<string, string, object?>? _ownDefaults;

        /// <summary>The classes of this package that give the properties of <paramref name="assembly"/> another default;
        /// <paramref name="find"/> takes a property and a class.</summary>
        internal static void AddOwnDefaults(System.Reflection.Assembly assembly, string[] properties, Func<string, string, object?> find)
            => s_ownDefaults[assembly] = (new HashSet<string>(properties, StringComparer.Ordinal), find);

        /// <summary>The metadata of a class with another default.</summary>
        private protected virtual AvaloniaPropertyMetadata? CreateDefaultMetadata(Type type, object? defaultValue) => null;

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

        public string Name => _name;
        public Type OwnerType => _ownerType;
        public Type PropertyType => _propertyType;
        public bool Inherits => _inherits;
        public bool IsAttached => _isAttached;
        public bool IsDirect => _isDirect;
        public bool IsReadOnly => _isReadOnly;
        public IObservable<AvaloniaPropertyChangedEventArgs> Changed { get { Heard(); return _changed; } }

        /// <summary>For each class of objects, by its number, whether .NET writes the value itself (<see cref="FerroChanges.Quiet"/>); 0 where that
        /// was not asked, and the version the answers are of.</summary>
        private protected long[] _answers = [];
        private protected uint _version;
        private bool _isHeard;
        private const long Known = 1L << 33, Validated = 1L << 34;

        /// <summary>Somebody who asks for the changes of the property on all objects listens to them, as far as this property knows.</summary>
        private protected void Heard()
        {
            if (_isHeard) return;
            (_isHeard, _answers) = (true, []);
            if (_isUnheard) FerroChanges.Heard(_slot.Address);
        }

        /// <summary>FerroUI was told that some classes do not hear the property.</summary>
        private bool _isUnheard;

        /// <summary>A change came that nobody who listens to the object hears: FerroUI keeps those of the class to itself when nobody else does.</summary>
        internal void ComesUnheard(AvaloniaObject target, int type)
        {
            if (_isHeard || NeedsSync || IsHeardBy(target.GetType())) return;
            _isUnheard = true;
            FerroChanges.Unheard(_slot.Address, (uint)type);
        }

        /// <summary>What a change has an effect on when nobody hears it, negative when somebody does.</summary>
        [System.Runtime.CompilerServices.MethodImpl(System.Runtime.CompilerServices.MethodImplOptions.AggressiveInlining)]
        internal long AnswerFor(AvaloniaObject target, nint address, int type)
        {
            var answers = _answers;
            return (uint)type < (uint)answers.Length && _version == FerroChanges.Version && answers[type] is not 0 and var answer ? answer : Ask(target, address, type);
        }

        private long Ask(AvaloniaObject target, nint address, int type)
        {
            ref readonly var slot = ref Slot;
            long answer = _isHeard || NeedsSync || IsHeardBy(target.GetType()) ? -1 : FerroChanges.Quiet(address, slot.Address, slot.Kind);
            // What FerroUI refuses, a property of .NET refuses before: one that does not leaves it to FerroUI.
            if (answer >= 0) answer = (answer & Validated) != 0 && !IsValidated ? -1 : answer | Known;
            if (_version != FerroChanges.Version) (_version, _answers) = (FerroChanges.Version, []);
            if (_answers.Length <= type) Array.Resize(ref _answers, type + 16);
            return _answers[type] = answer;
        }

        private protected virtual bool IsValidated => false;

        /// <summary>Whether a class reacts to a change itself: one of an application does when it overrides the member for that.</summary>
        private bool IsHeardBy(Type type)
        {
            const System.Reflection.BindingFlags Declared = System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.Public | System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.DeclaredOnly;
            for (var t = type; t != null && t != typeof(AvaloniaObject); t = t.BaseType)
                if (OwnAssemblies.Contains(t))
                {
                    foreach (var own in t.GetCustomAttributes(typeof(FerroHearsAttribute), false))
                        if (((FerroHearsAttribute)own).Hears(_name)) return true;
                }
                else if (t.GetMethod("OnPropertyChanged", Declared) != null || t.GetMethod("OnPropertyChangedCore", Declared) != null) return true;
            return false;
        }

        public IndexerDescriptor Bind() => new() { Property = this };
        public bool Equals(AvaloniaProperty? other) => ReferenceEquals(this, other);
        public override bool Equals(object? obj) => ReferenceEquals(this, obj);
        public override int GetHashCode() => Id;
        public override string ToString() => $"{_ownerType.Name}.{_name}";

        public AvaloniaPropertyMetadata GetMetadata<T>() where T : AvaloniaObject => GetMetadata(typeof(T));
        public AvaloniaPropertyMetadata GetMetadata(AvaloniaObject owner) => GetMetadata(owner.GetType());
        /// <summary>The metadata of the classes that were asked for, replaced as a whole when one is added: every read
        /// of a value that is not set comes here, so it takes no lock and does not walk the base classes.</summary>
        private volatile Dictionary<Type, AvaloniaPropertyMetadata>? _resolved;
        private volatile bool _hasOwnMetadata;

        public AvaloniaPropertyMetadata GetMetadata(Type type)
        {
            if (!_hasOwnMetadata) return _defaultMetadata;
            return _resolved is { } resolved && resolved.TryGetValue(type, out var metadata) ? metadata : ResolveMetadata(type);
        }

        private AvaloniaPropertyMetadata ResolveMetadata(Type type)
        {
            lock (_metadataByType)
            {
                var metadata = _defaultMetadata;
                for (var t = type; t != null; t = t.BaseType)
                {
                    if (!_metadataByType.TryGetValue(t, out var own))
                    {
                        if (_ownDefaults is null || !OwnAssemblies.Contains(t)) continue;
                        var value = _ownDefaults($"{_ownerType.FullName}.{_name}", t.FullName!);
                        if (ReferenceEquals(value, UnsetValue) || CreateDefaultMetadata(t, value) is not { } created) continue;
                        created.Merge(GetMetadata(t.BaseType!), this);
                        _metadataByType[t] = own = created;
                    }
                    metadata = own;
                    break;
                }
                _resolved = _resolved is { } known
                    ? new Dictionary<Type, AvaloniaPropertyMetadata>(known) { [type] = metadata }
                    : new Dictionary<Type, AvaloniaPropertyMetadata> { [type] = metadata };
                return metadata;
            }
        }

        private protected void SetMetadata(Type type, AvaloniaPropertyMetadata metadata)
        {
            lock (_metadataByType)
            {
                _metadataByType[type] = metadata;
                _resolved = null;
                _hasOwnMetadata = true;
            }
        }

        /// <summary>FerroUI is not given this property: what it is about, only .NET knows.</summary>
        internal void KeepManaged() => (FerroPropertyId, FastSyncKind) = (0, FerroFastSyncKind.Generic);

        /// <summary>Gives FerroUI a value that changed without being replaced.</summary>
        internal void SyncTo(AvaloniaObject target, object? value) => target.SyncPropertyToFerro(this, null, value);

        /// <summary>Whether anything observes the changes of this property on every object.</summary>
        internal virtual bool HasChangedObservers => _changed.HasObservers;

        public bool IsValidValue(object? value)
        {
            if (ReferenceEquals(value, UnsetValue)) return true;
            if (value is null) return !_propertyType.IsValueType || Nullable.GetUnderlyingType(_propertyType) != null;
            return _propertyType.IsInstanceOfType(value);
        }

        internal virtual object? GetDefaultValueUntyped(Type type) => _propertyType.IsValueType ? Activator.CreateInstance(_propertyType) : null;
        internal virtual object? AllowedUntyped(AvaloniaObject owner, object? value) => value;
        /// <summary>The coerced value. One the property refuses is an error of who sets it (<paramref name="isSet"/>); else the default
        /// takes its place.</summary>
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
        public new IObservable<AvaloniaPropertyChangedEventArgs<TValue>> Changed { get { Heard(); return _typedChanged; } }
        internal override bool HasChangedObservers => _typedChanged.HasObservers || base.HasChangedObservers;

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

        internal bool HasDefaultValue => _defaultValue.HasValue;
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
        private protected override bool IsValidated => _validate is not null;

        private protected override bool IsSlotKind(uint kind) => kind switch
        {
            1 => typeof(TValue).IsEnum && FerroEnums.AreSame(typeof(TValue).FullName!),
            2 => typeof(TValue) == typeof(double), 3 => typeof(TValue) == typeof(bool), 4 => typeof(TValue) == typeof(int),
            5 => typeof(TValue) == typeof(Thickness), 6 => typeof(TValue) == typeof(CornerRadius), 7 => typeof(TValue) == typeof(Rect),
            8 => typeof(TValue) == typeof(Point), 9 => typeof(TValue) == typeof(Size), 10 => typeof(TValue) == typeof(Vector),
            11 => typeof(TValue) == typeof(Media.Color), 12 => typeof(TValue).IsEnum || typeof(TValue) == typeof(long), FerroSlots.Object => true, _ => false,
        };

        private static uint KindOfValues => typeof(TValue) == typeof(double) ? 2u : typeof(TValue) == typeof(bool) ? 3u : typeof(TValue) == typeof(int) ? 4u
            : typeof(TValue) == typeof(Thickness) ? 5u : typeof(TValue) == typeof(CornerRadius) ? 6u : typeof(TValue) == typeof(Rect) ? 7u
            : typeof(TValue) == typeof(Point) ? 8u : typeof(TValue) == typeof(Size) ? 9u : typeof(TValue) == typeof(Vector) ? 10u
            : typeof(TValue) == typeof(Media.Color) ? 11u : typeof(TValue).IsEnum || typeof(TValue) == typeof(long) ? 12u : FerroSlots.Object;

        /// <summary>Whether a value is an object to FerroUI, which has its place: what has no form both sides know.</summary>
        internal static bool HasObjects
        {
            [System.Runtime.CompilerServices.MethodImpl(System.Runtime.CompilerServices.MethodImplOptions.AggressiveInlining)]
            get => KindOfValues == FerroSlots.Object;
        }

        private protected override unsafe FerroSlotProperty RegisterSlot()
        {
            ulong* room = stackalloc ulong[4];
            *room = 0;
            // FerroUI knows no default that is an object: .NET has it.
            // The one beside a property of FerroUI has a name of its own: handlers of FerroUI go by the name, too.
            return FerroSlots.Register((FerroPropertyId > 0 ? $"{_ownerType.FullName}:{_name}" : _name).Replace('.', ':'), FerroPropertyId > 0 ? 0 : FerroClasses.Of(_ownerType), KindOfValues, HasObjects ? room : ToSlot(GetDefaultValue(_ownerType), KindOfValues, room), _inherits);
        }

        private protected override void SendCoercion(Type type)
        {
            if (GetMetadata(type).CoerceValue is not null) FerroSlots.Coerces(_slot.Address, FerroClasses.Of(type), _slot.Kind, Id);
        }

        /// <summary>The bytes of a value in a slot, for one that is no object.</summary>
        internal static int SlotSize
        {
            [System.Runtime.CompilerServices.MethodImpl(System.Runtime.CompilerServices.MethodImplOptions.AggressiveInlining)]
            get => typeof(TValue).IsEnum ? sizeof(long) : System.Runtime.CompilerServices.Unsafe.SizeOf<TValue>();
        }

        /// <summary>The address of a value in the form FerroUI keeps it: an enumeration is a number in 64 bits.</summary>
        internal static unsafe void* ToSlot(TValue value, uint kind, ulong* room)
        {
            if (kind is 1 or 12)
                *(long*)room = System.Runtime.CompilerServices.Unsafe.SizeOf<TValue>() switch
                {
                    1 => System.Runtime.CompilerServices.Unsafe.As<TValue, byte>(ref value), 2 => System.Runtime.CompilerServices.Unsafe.As<TValue, short>(ref value),
                    4 => System.Runtime.CompilerServices.Unsafe.As<TValue, int>(ref value), _ => System.Runtime.CompilerServices.Unsafe.As<TValue, long>(ref value),
                };
            else System.Runtime.CompilerServices.Unsafe.WriteUnaligned(room, value);
            return room;
        }

        internal override unsafe void SendDefault(Type type)
        {
            if (Slot.Kind is 0 or 1 or FerroSlots.Object || FerroClasses.Of(type) is not (not 0 and var known) || !s_defaults.TryGetValue(type, out var own) || !own.Contains(this)) return;
            ulong* room = stackalloc ulong[4];
            FerroSlots.SetDefault(Slot.Address, known, Slot.Kind, ToSlot(GetDefaultValue(type), Slot.Kind, room));
        }

        internal override object? RouteGetValue(AvaloniaObject target) => target.GetValue(this);
        internal override object? RouteGetBaseValue(AvaloniaObject target) => target.GetBaseValueCore(this) is { HasValue: true } value ? value.Value : UnsetValue;
        internal override IDisposable? RouteSetValue(AvaloniaObject target, object? value, BindingPriority priority)
        {
            if (ReferenceEquals(value, BindingOperations.DoNothing)) return null;
            if (!ReferenceEquals(value, UnsetValue)) return target.SetValue(this, (TValue)Taken(value)!, priority);
            if (priority == BindingPriority.LocalValue) target.ClearValue(this);
            return null;
        }
        internal override void RouteSetCurrentValue(AvaloniaObject target, object? value)
        {
            if (ReferenceEquals(value, BindingOperations.DoNothing)) return;
            if (ReferenceEquals(value, UnsetValue)) target.ClearValue(this);
            else target.SetCurrentValue(this, (TValue)Taken(value)!);
        }
        internal override void RouteClearValue(AvaloniaObject target) => target.ClearValue(this);
        internal override IDisposable RouteBind(AvaloniaObject target, IObservable<object?> source, BindingPriority priority) => target.Bind(this, source, priority);
        internal override unsafe void ValueChanged(AvaloniaObject target, BindingPriority priority, int flags, nint values)
            => target.ValueChanged(this, (flags & 2) != 0 ? target.FromForm(this, (void*)values) : GetDefaultValue(target), target.FromForm(this, (void*)(values + 32)), priority, (flags & 1) != 0);
        internal override unsafe bool Coerce(AvaloniaObject target, nint value) => target.Coerce(this, (void*)value);
        internal override unsafe uint WriteGiven(AvaloniaObject holder, object? value, void* room)
        {
            var typed = (TValue)Taken(value)!;
            if (_validate?.Invoke(typed) == false) throw new ArgumentException($"{value} is not a valid value for '{Name}.");
            if (HasObjects) *(FerroObjectForm*)room = holder.KeepValue(typed);
            else ToSlot(typed, Slot.Kind, (ulong*)room);
            return Slot.Kind;
        }

        /// <summary>What the property has of a value of a binding: its default where it does not take the value.</summary>
        internal TValue Allowed(AvaloniaObject owner, TValue value) => _validate is null || _validate(value) ? value : GetDefaultValue(owner);
        internal override object? AllowedUntyped(AvaloniaObject owner, object? value) => value is TValue typed ? Allowed(owner, typed) : value;

        public TValue GetDefaultValue(AvaloniaObject owner) => GetDefaultValue(owner.GetType());
        public TValue GetDefaultValue(Type type) => GetMetadata(type).DefaultValue;
        public new StyledPropertyMetadata<TValue> GetMetadata(AvaloniaObject owner) => GetMetadata(owner.GetType());
        public new StyledPropertyMetadata<TValue> GetMetadata(Type type) => base.GetMetadata(type) as StyledPropertyMetadata<TValue> ?? (StyledPropertyMetadata<TValue>)_defaultMetadata;
        public TValue CoerceValue(AvaloniaObject instance, TValue baseValue)
        {
            var coerce = GetMetadata(instance).CoerceValue;
            if (coerce is null) return baseValue;
            return coerce(instance, baseValue);
        }
        public void OverrideDefaultValue<T>(TValue defaultValue) where T : AvaloniaObject => OverrideDefaultValue(typeof(T), defaultValue);
        public void OverrideDefaultValue(Type type, TValue defaultValue) => OverrideMetadata(type, new StyledPropertyMetadata<TValue>(new Optional<TValue>(defaultValue)));
        public void OverrideMetadata<T>(StyledPropertyMetadata<TValue> metadata) where T : AvaloniaObject => OverrideMetadata(typeof(T), metadata);
        public void OverrideMetadata(Type type, StyledPropertyMetadata<TValue> metadata)
        {
            if (metadata.HasDefaultValue && !OwnAssemblies.Contains(type)) s_defaults.GetOrAdd(type, static _ => new()).Add(this);
            var baseMeta = GetMetadata(type.BaseType ?? typeof(AvaloniaObject));
            metadata.Merge(baseMeta, this);
            SetMetadata(type, metadata);
            if (_slot.Address == 0) return;
            if (metadata.HasDefaultValue && !OwnAssemblies.Contains(type)) SendDefault(type);
            SendCoercion(type);
        }
        public StyledProperty<TValue> AddOwner<TOwner>(StyledPropertyMetadata<TValue>? metadata = null) where TOwner : AvaloniaObject
        {
            if (metadata != null) OverrideMetadata(typeof(TOwner), metadata);
            AvaloniaPropertyRegistry.Instance.Register(typeof(TOwner), this);
            return this;
        }
        internal override object? GetDefaultValueUntyped(Type type) => GetDefaultValue(type);

        private protected override AvaloniaPropertyMetadata? CreateDefaultMetadata(Type type, object? defaultValue)
            => new StyledPropertyMetadata<TValue>(new Optional<TValue>((TValue)defaultValue!));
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
            SetMetadata(type, metadata);
        }
        internal override object? RouteGetValue(AvaloniaObject target) => target.GetValue(this);
        internal override IDisposable? RouteSetValue(AvaloniaObject target, object? value, BindingPriority priority)
        {
            RouteSetCurrentValue(target, value);
            return null;
        }
        internal override void RouteSetCurrentValue(AvaloniaObject target, object? value)
        {
            if (ReferenceEquals(value, BindingOperations.DoNothing)) return;
            if (ReferenceEquals(value, UnsetValue)) target.ClearValue(this);
            else target.SetValue(this, (TValue)Taken(value)!);
        }
        internal override void RouteClearValue(AvaloniaObject target) => target.ClearValue(this);
        internal override IDisposable RouteBind(AvaloniaObject target, IObservable<object?> source, BindingPriority priority) => target.Bind(this, source);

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

        internal bool IsEffectiveValueChange { get; init; } = true;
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
}
