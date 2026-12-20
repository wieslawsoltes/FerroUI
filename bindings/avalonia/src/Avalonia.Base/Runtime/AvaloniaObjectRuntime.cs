#nullable enable
using System;
using System.Buffers;
using System.Collections.Generic;
using System.ComponentModel;
using System.Globalization;
using System.Linq;
using System.Numerics;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using Avalonia.Data;
using Avalonia.Media;
using Avalonia.Threading;
using FerroUI.Avalonia.Interop;

namespace Avalonia
{
    /// <summary>An object with properties. FerroUI keeps the values, with their priorities, sources, coercion and inheritance (<c>store.rs</c>);
    /// this class reads them in the memory of FerroUI, writes them with one call, and tells the changes FerroUI reports.</summary>
    public partial class AvaloniaObject : IFerroHolder, IFerroElement
    {
        private static readonly System.Collections.Concurrent.ConcurrentDictionary<Type, long> s_typeIdCache = new();

        static AvaloniaObject()
        {
            FerroClasses.IsOwn = OwnAssemblies.Contains;
            FerroClasses.CanWait = static type =>
            {
                if (!typeof(Visual).IsAssignableFrom(type)) return false;
                for (var t = type; t != typeof(Visual); t = t.BaseType!)
                    if (t.Name is "TopLevel" or "Popup" && OwnAssemblies.Contains(t)) return false;
                return true;
            };
        }

        private ulong _ferroHandle;
        /// <summary>The address of the object in FerroUI, where its values are.</summary>
        private nint _address;
        /// <summary>What both sides know of the object (<see cref="FerroRecord"/>), 0 for one FerroUI made.</summary>
        private nint _record;
        private bool _handleInitialized;
        /// <summary>The weak handle FerroUI knows this object by.</summary>
        private GCHandle _weak;
        private protected GCHandle Weak => _weak;
        /// <summary>The objects that are values of this one: FerroUI has their places.</summary>
        private FerroHeld _held;
        private Dictionary<int, object?>? _directStore;
        private Dictionary<int, IDisposable>? _bindings;
        private AvaloniaObject? _inheritanceParent;
        private List<WeakReference<AvaloniaObject>>? _inheritanceChildren;
        private PropertyChangedEventHandler? _inpcHandler;
        private List<StyleValueFrame>? _styleFrames;

        public AvaloniaObject()
        {
            InitializeNativeHandle();
        }

        /// <summary>
        /// Owns the element of FerroUI.
        /// </summary>
        private sealed class NativeElement(ulong handle) : FerroOwner
        {
            private bool _left;

            internal void SetLeft(bool left)
            {
                if (_left != left) FerroHandleRegistry.ElementLeft(_left = left);
            }

            protected override void Release()
            {
                SetLeft(false);
                FerroHandleRegistry.ScheduleRelease(handle, Weak);
            }
        }

        private NativeElement? _native;

        
        /// <summary>The element left the tree, or came back: one that left may wait for the collector.</summary>
        private protected void SetLeftTree(bool left) => _native?.SetLeft(left);

        /// <summary>Somebody asks for the changes of the bounds: FerroUI tells them only then.</summary>
        private protected virtual void OnBoundsRequested() { }

        /// <summary>Somebody asks for the changes of a value FerroUI gives the element.</summary>
        private protected virtual void OnReportRequested() { }

        /// <summary>Gets the underlying native FerroUI C ABI handle, lazily creating it if needed.</summary>
        public ulong FerroHandle
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get
            {
                if (!_handleInitialized) InitializeNativeHandle();
                return _ferroHandle;
            }
        }

        private static long ResolveCachedTypeId(Type type) =>
            s_typeIdCache.GetOrAdd(type, static t =>
            {
                for (var cur = t; cur != null && cur != typeof(AvaloniaObject); cur = cur.BaseType)
                {
                    if (FerroIds.TypeIdByName.TryGetValue(cur.Name, out var id) && id > 0)
                        return id;
                }
                return 0;
            });

        /// <summary>Makes the object of FerroUI: a type of FerroUI stands for each class of .NET.</summary>
        protected virtual ulong CreateNativeFerroHandle()
        {
            if (!FerroNative.IsAvailable) return 0;
            FerroNative.EnsureUiInitialized();
            var made = FerroClasses.Make(GetType(), GCHandle.ToIntPtr(_weak));
            (_address, _record) = (made.Object, made.Record);
            return made.Handle;
        }

        [ThreadStatic] private static ulong s_existing;
        /// <summary>FerroUI made the element, and gives it its look.</summary>
        private protected bool _isOfFerro;

        /// <summary>The object of something FerroUI has made itself: the one it has, or one <paramref name="make"/> makes. Takes <paramref name="handle"/> over.
        /// With <paramref name="hasLook"/> FerroUI gives it its look too, else the styles of .NET do.</summary>
        internal static T? Existing<T>(ulong handle, Func<T> make, bool hasLook = true) where T : AvaloniaObject
        {
            if (handle == 0) return null;
            if (FerroElementBridge.ElementOf(handle) is T known)
            {
                FerroElementBridge.Release(handle);
                return known;
            }
            s_existing = handle;
            try
            {
                var made = make();
                _ = made.FerroHandle;
                made._isOfFerro = hasLook;
                (made as Visual)?.EnsureElement();
                return made;
            }
            finally { s_existing = 0; }
        }

        private void InitializeNativeHandle()
        {
            if (_handleInitialized) return;
            _handleInitialized = true;
            if (!FerroNative.IsAvailable) return;
            _weak = FerroWeak.For(this);
            ulong handle = s_existing != 0 ? System.Threading.Interlocked.Exchange(ref s_existing, 0) : CreateNativeFerroHandle();
            if (handle == 0) throw new InvalidOperationException($"FerroUI has no object for {GetType()}.");
            _ferroHandle = handle;
            _native = new NativeElement(handle) { Weak = GCHandle.ToIntPtr(_weak) };
            if (_address == 0) _address = FerroSlots.AddressOf(handle);
            OnNativeObjectCreated(handle);
            OnNativeHandleCreated(handle);
        }

        /// <summary>The handle for a property of FerroUI that takes what this object is there; 0 for one FerroUI keeps values for only.</summary>
        internal ulong Counterpart => IsCounterpart ? _ferroHandle : 0;
        private protected virtual bool IsCounterpart => FerroClasses.Of(GetType()) != FerroClasses.Of(typeof(AvaloniaObject));

        /// <summary>FerroUI knew what the class overrides when it made the object.</summary>
        private protected unsafe bool IsMadeKnown => _record != 0 && ((FerroRecord*)_record)->IsKnown;

        /// <summary>FerroUI initializes the element: what waits for that, as the coercion of a range, is done.</summary>
        private protected void InitializeInFerro()
        {
            if (_address != 0) FerroNative.Check(FerroClasses.Initialized(_address));
        }

        /// <summary>The address for a call: without an object of FerroUI there are no values.</summary>
        private nint Address => _address != 0 ? _address : throw new InvalidOperationException($"FerroUI is not there, so {GetType()} has no values.");

        protected virtual void OnNativeHandleCreated(ulong handle) { }

        /// <summary>As <see cref="OnNativeHandleCreated"/>, for what is no element of the tree.</summary>
        private protected virtual void OnNativeObjectCreated(ulong handle) { }

        public Dispatcher Dispatcher => Dispatcher.UIThread;
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        private void VerifyAccessIfStrict()
        {
            if (Dispatcher.UIThread.HasStrictThreadAffinity)
                VerifyAccess();
        }

        /// <summary>The objects that inherit values from this one.</summary>
        internal int InheritanceChildCount => _inheritanceChildren?.Count ?? 0;
        internal AvaloniaObject? InheritanceChildAt(int index) => _inheritanceChildren![index].TryGetTarget(out var child) ? child : null;

        protected internal AvaloniaObject? InheritanceParent
        {
            get => _inheritanceParent;
            set
            {
                if (ReferenceEquals(_inheritanceParent, value)) return;
                _inheritanceParent?._inheritanceChildren?.RemoveAll(child => !child.TryGetTarget(out var target) || ReferenceEquals(target, this));
                _inheritanceParent = value;
                if (value is not null) (value._inheritanceChildren ??= new(4)).Add(new WeakReference<AvaloniaObject>(this));
                if (_address != 0) FerroNative.Check(FerroSlots.Inherit(_address, value?._address ?? 0));
                OnInheritanceParentChanged();
            }
        }

        protected virtual void OnInheritanceParentChanged() { }

        public object? this[AvaloniaProperty property]
        {
            get => GetValue(property);
            set => SetValue(property, value);
        }

        public BindingBase this[IndexerDescriptor binding]
        {
            get => binding?.Property is { } property
                ? new CompiledBinding(new CompiledBindingPathBuilder().Property(property, PropertyAccessor.Of).Build()) { Source = this, Mode = binding.Mode, Priority = binding.Priority }
                : throw new ArgumentException("The IndexerDescriptor has no property.");
            set
            {
                if (binding?.Property != null && value != null)
                    Bind(binding.Property, value);
            }
        }

        private EventHandler<AvaloniaPropertyChangedEventArgs>? _propertyChanged;

        public event EventHandler<AvaloniaPropertyChangedEventArgs>? PropertyChanged
        {
            add
            {
                if (_propertyChanged == null) OnBoundsRequested();
                HearAll();
                _propertyChanged += value;
            }
            remove => _propertyChanged -= value;
        }

        private void HearAll() => Hear(ulong.MaxValue);

        /// <summary>Somebody listens to the properties with these IDs modulo 64: their changes are told, one by one.</summary>
        private unsafe void Hear(ulong properties)
        {
            // From any thread: FerroUI adds to it on its own.
            if (_record != 0) System.Threading.Interlocked.Or(ref ((FerroRecord*)_record)->Watch, properties);
        }

        /// <summary>The event for a listener that wants one property: only one that wants the bounds has FerroUI tell them.</summary>
        internal void AddPropertyListener(EventHandler<AvaloniaPropertyChangedEventArgs> handler, bool bounds)
        {
            if (bounds) OnBoundsRequested();
            HearAll();
            _propertyChanged += handler;
        }

        internal void AddPropertyListener(EventHandler<AvaloniaPropertyChangedEventArgs> handler, AvaloniaProperty property)
        {
            if (property.ReportedBy is not null) OnReportRequested();
            if (property.Name == "Bounds") OnBoundsRequested();
            Hear(1UL << (int)(property.Slot.Id & 63));
            _propertyChanged += handler;
        }

        internal void RemovePropertyListener(EventHandler<AvaloniaPropertyChangedEventArgs> handler) => _propertyChanged -= handler;

        event PropertyChangedEventHandler? INotifyPropertyChanged.PropertyChanged
        {
            add { HearAll(); _inpcHandler += value; }
            remove => _inpcHandler -= value;
        }

        public bool CheckAccess() => Dispatcher.UIThread.CheckAccess();
        public void VerifyAccess() => Dispatcher.UIThread.VerifyAccess();

        public sealed override bool Equals(object? obj) => ReferenceEquals(this, obj);
        public sealed override int GetHashCode() => RuntimeHelpers.GetHashCode(this);

        internal bool TryGetDirectStoreValue<T>(AvaloniaProperty prop, out T value)
        {
            if (_directStore != null && _directStore.TryGetValue(prop.Id, out var raw))
            {
                value = raw is T tv ? tv : default!;
                return true;
            }
            value = default!;
            return false;
        }

        internal void SetDirectStoreValue<T>(AvaloniaProperty prop, T value)
        {
            _directStore ??= new Dictionary<int, object?>(4);
            _directStore[prop.Id] = value;
        }

        // ---- Values ------------------------------------------------------------------------------------------------------

        ref FerroHeld IFerroHolder.Held => ref _held;
        private nint Holder => GCHandle.ToIntPtr(_weak);

        void IFerroElement.ElementValueChanged(int property, int priority, int flags, nint values) => AvaloniaProperty.OfNumber(property).ValueChanged(this, (BindingPriority)priority, flags, values);
        bool IFerroElement.ElementCoerce(int property, nint value) => AvaloniaProperty.OfNumber(property).Coerce(this, value);

        /// <summary>A value in the form it crosses in as one of .NET: an object lies here, or with the one that gave it.</summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal unsafe T FromForm<T>(StyledProperty<T> property, void* value)
            => !StyledProperty<T>.HasObjects ? Unsafe.ReadUnaligned<T>(value) : Object(property, (FerroObjectForm*)value);

        private unsafe T Object<T>(StyledProperty<T> property, FerroObjectForm* form)
            => form == null || form->Number == 0 ? property.GetDefaultValue(this) : _held.Read(in *form, Holder) is T typed ? typed : default!;

        public unsafe T GetValue<T>(StyledProperty<T> property)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            ref readonly var slot = ref property.Slot;
            byte* value = FerroSlots.Find(_address, slot.Id, out bool elsewhere);
            return value != null ? StyledProperty<T>.HasObjects ? Object(property, *(FerroObjectForm**)value) : Unsafe.ReadUnaligned<T>(value) : elsewhere || property._inherits ? ReadElsewhere(property) : property.GetDefaultValue(this);
        }

        /// <summary>A value that is in no slot of this object: one it inherits, one of a style or an animation, or one too many.</summary>
        [MethodImpl(MethodImplOptions.NoInlining)]
        private unsafe T ReadElsewhere<T>(StyledProperty<T> property)
        {
            ulong* room = stackalloc ulong[4];
            return FerroSlots.Read(Address, property.Slot.Address, property.Slot.Kind, room) >= 0 ? FromForm(property, room) : property.GetDefaultValue(this);
        }

        public T GetValue<T>(DirectPropertyBase<T> property)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            return property.InvokeGetter(this);
        }

        public object? GetValue(AvaloniaProperty property)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            return property.RouteGetValue(this);
        }

        internal unsafe Optional<T> GetBaseValueCore<T>(StyledProperty<T> property)
        {
            ulong* room = stackalloc ulong[4];
            return FerroSlots.Base(Address, property.Slot.Address, property.Slot.Kind, room) ? new Optional<T>(FromForm(property, room)) : default;
        }

        public Optional<T> GetBaseValue<T>(StyledProperty<T> property)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            return GetBaseValueCore(property);
        }

        internal object? GetBaseValueBoxed(AvaloniaProperty property) => property.RouteGetBaseValue(this);

        /// <summary>The priority of a value and 1, or 255 for none, with 256 for an animated one, 512 for one that is set and 1024 for a current value over it.</summary>
        private int StateOf(AvaloniaProperty property) => FerroSlots.State(Address, property.Slot.Address);
        internal BindingPriority GetEffectivePriority(AvaloniaProperty property)
            => property.IsDirect ? BindingPriority.LocalValue : (StateOf(property) & 255) is var priority && priority == 255 ? BindingPriority.Unset : (BindingPriority)(priority - 1);

        public bool IsSet(AvaloniaProperty property)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            return !property.IsDirect && (StateOf(property) & 512) != 0;
        }

        public bool IsAnimating(AvaloniaProperty property)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            return !property.IsDirect && (StateOf(property) & 256) != 0;
        }

        internal Diagnostics.AvaloniaPropertyValue GetDiagnosticCore(AvaloniaProperty property)
            => new(property, property.RouteGetValue(this), GetEffectivePriority(property), null, !property.IsDirect && (StateOf(property) & 1024) != 0);

        /// <summary>Whether a value says that there is none, or that nothing is to be done. One of a value type never does, and is not boxed to see.</summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        private static bool IsMark<T>(T value, out bool isUnset)
        {
            isUnset = !typeof(T).IsValueType && ReferenceEquals(value, AvaloniaProperty.UnsetValue);
            return isUnset || !typeof(T).IsValueType && ReferenceEquals(value, BindingOperations.DoNothing);
        }

        private static void ValidatePriority(BindingPriority priority)
        {
            if (priority < BindingPriority.Animation || priority >= BindingPriority.Inherited) throw new ArgumentException($"Invalid priority ${priority}");
        }

        public IDisposable? SetValue(AvaloniaProperty property, object? value, BindingPriority priority = BindingPriority.LocalValue)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            return property.RouteSetValue(this, value, priority);
        }

        public IDisposable? SetValue<T>(StyledProperty<T> property, T value, BindingPriority priority = BindingPriority.LocalValue)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            ValidatePriority(priority);
            if (IsMark(value, out bool isUnset))
            {
                if (isUnset && priority == BindingPriority.LocalValue) ClearValue(property);
                return null;
            }
            if (property.ValidateValue?.Invoke(value) == false) throw new ArgumentException($"{value} is not a valid value for '{property.Name}.");
            if (priority != BindingPriority.LocalValue) return new ValueSource<T>(this, property, priority, value);
            Write(property, value, current: false);
            return null;
        }

        public void SetValue<T>(DirectPropertyBase<T> property, T value)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (property.IsReadOnly && !OwnAssemblies.Contains(property.OwnerType)) throw new ArgumentException($"The property {property.Name} is readonly.");
            property.InvokeSetter(this, value);
        }

        public void SetCurrentValue(AvaloniaProperty property, object? value)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            property.RouteSetCurrentValue(this, value);
        }

        public void SetCurrentValue<T>(StyledProperty<T> property, T value)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (!IsMark(value, out bool isUnset)) Write(property, value, current: true);
            else if (isUnset) ClearValue(property);
        }

        /// <summary>Gives FerroUI a value of this object. It tells the change before this returns (<see cref="ValueChanged{T}"/>).</summary>
        private unsafe void Write<T>(StyledProperty<T> property, T value, bool current)
        {
            ref readonly var slot = ref property.Slot;
            ulong* room = stackalloc ulong[4];
            if (!StyledProperty<T>.HasObjects)
            {
                if (!current && _record != 0)
                {
                    var record = (FerroRecord*)_record;
                    if ((record->Watch & 1UL << (int)(slot.Id & 63)) == 0 && property.AnswerFor(this, _address, record->Class) is >= 0 and var answer
                        && FerroChanges.Write(_address, _record, slot.Id, answer, StyledProperty<T>.ToSlot(value, slot.Kind, room), StyledProperty<T>.SlotSize)) return;
                }
                FerroNative.Check(FerroSlots.Write(Address, slot.Address, slot.Kind, StyledProperty<T>.ToSlot(value, slot.Kind, room), current));
                return;
            }
            *(FerroObjectForm*)room = _held.Keep(value, Holder);
            FerroNative.Check(FerroSlots.Write(Address, slot.Address, slot.Kind, room, current));
            FerroFreed.Take();
        }

        public void ClearValue(AvaloniaProperty property)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            property.RouteClearValue(this);
        }

        public void ClearValue<T>(AvaloniaProperty<T> property) => ClearValue((AvaloniaProperty)property);
        public void ClearValue<T>(DirectPropertyBase<T> property)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            property.InvokeSetter(this, property.GetUnsetValue(this));
        }

        public void ClearValue<T>(StyledProperty<T> property)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            FerroNative.Check(FerroSlots.Clear(Address, property.Slot.Address));
            if (StyledProperty<T>.HasObjects) FerroFreed.Take();
        }

        public void CoerceValue(AvaloniaProperty property)
        {
            VerifyAccessIfStrict();
            if (!property.IsDirect) FerroNative.Check(FerroSlots.CoerceValue(Address, property.Slot.Address));
        }

        /// <summary>What .NET makes of a value FerroUI is about to take: whether it is another one.</summary>
        internal unsafe bool Coerce<T>(StyledProperty<T> property, void* value)
        {
            if (property.GetMetadata(this).CoerceValue is not { } coerce) return false;
            var given = FromForm(property, value);
            var coerced = coerce(this, given);
            if (EqualityComparer<T>.Default.Equals(given, coerced)) return false;
            if (StyledProperty<T>.HasObjects) *(FerroObjectForm*)value = _held.Keep(coerced, Holder);
            else StyledProperty<T>.ToSlot(coerced, property.Slot.Kind, (ulong*)value);
            return true;
        }

        /// <summary>FerroUI gave a property another value, whatever made it do so.</summary>
        internal unsafe void ValueChanged<T>(StyledProperty<T> property, T old, T value, BindingPriority priority, bool isEffective)
        {
            if (!StyledProperty<T>.HasObjects && _record != 0 && (((FerroRecord*)_record)->Watch & 1UL << (int)(property.Slot.Id & 63)) == 0)
                property.ComesUnheard(this, ((FerroRecord*)_record)->Class);
            // FerroUI itself may hear the value, as for a binding between two elements: in .NET nobody does.
            if (!StyledProperty<T>.HasObjects && isEffective && _record != 0 && _propertyChanged == null && _inpcHandler == null
                && property.AnswerFor(this, _address, ((FerroRecord*)_record)->Class) >= 0) return;
            if (StyledProperty<T>.HasObjects && EqualityComparer<T>.Default.Equals(old, value)) return;
            if (isEffective && property.NeedsSync) SyncPropertyToFerroTyped(property, old, value);
            var args = new AvaloniaPropertyChangedEventArgs<T>(this, property, new Optional<T>(old), new BindingValue<T>(value), priority) { IsEffectiveValueChange = isEffective };
            if (isEffective) RaiseChanged(property, args);
            else OnPropertyChangedCore(args);
        }

        /// <summary>A value at a priority, or a source of values: what FerroUI has from it goes when it is disposed.</summary>
        private sealed unsafe class ValueSource<T> : IDisposable, IObserver<T>, IObserver<BindingValue<T>>
        {
            private readonly WeakReference<AvaloniaObject> _owner;
            private readonly StyledProperty<T> _property;
            private readonly bool _validates;
            private long _number;
            private IDisposable? _subscription;

            public ValueSource(AvaloniaObject owner, StyledProperty<T> property, BindingPriority priority, T value)
            {
                (_owner, _property) = (new(owner), property);
                ulong* room = stackalloc ulong[4];
                _number = FerroSlots.Set(owner.Address, property.Slot.Address, property.Slot.Kind, ToForm(owner, value, room), (int)priority);
            }

            public ValueSource(AvaloniaObject owner, StyledProperty<T> property, BindingPriority priority)
            {
                (_owner, _property) = (new(owner), property);
                _validates = owner.IsDataValidationEnabled(property);
                _number = FerroSlots.Open(owner.Address, property.Slot.Address, property.Slot.Kind, (int)priority);
            }

            public ValueSource<T> From(IDisposable subscription)
            {
                if (_number == 0) subscription.Dispose();
                else _subscription = subscription;
                return this;
            }

            private void* ToForm(AvaloniaObject owner, T value, ulong* room)
            {
                if (!StyledProperty<T>.HasObjects) return StyledProperty<T>.ToSlot(value, _property.Slot.Kind, room);
                *(FerroObjectForm*)room = owner._held.Keep(value, owner.Holder);
                return room;
            }

            public void OnNext(T value)
            {
                if (IsMark(value, out bool isUnset)) { if (isUnset) Next(0, default!); return; }
                Next(2, value);
                Validated(BindingValueType.Value, null);
            }

            public void OnNext(BindingValue<T> value)
            {
                if (value.Type == BindingValueType.DoNothing) return;
                if (value.HasValue) Next(2, value.Value);
                else if (value.Type != BindingValueType.DataValidationError) Next(0, default!);
                Validated(value.Type, value.Error);
            }

            /// <summary>The source for values of any type.</summary>
            public sealed class Untyped(ValueSource<T> source) : IObserver<object?>
            {
                public void OnNext(object? value) => source.OnNext(BindingValue<T>.FromUntyped(value));
                public void OnCompleted() => source.OnCompleted();
                public void OnError(Exception error) => source.OnError(error);
            }

            private void Next(int state, T value)
            {
                if (_number == 0) return;
                if (!_owner.TryGetTarget(out var owner)) { Dispose(); return; }
                ulong* room = stackalloc ulong[4];
                int status = FerroSlots.Next(_number, state, state == 2 ? ToForm(owner, _property.Allowed(owner, value), room) : room);
                if (status == 1) { if (state == 2 && StyledProperty<T>.HasObjects) owner._held.Empty(*(FerroObjectForm*)room); }
                else FerroNative.Check(status);
                FerroFreed.Take();
            }

            private void Validated(BindingValueType type, Exception? error)
            {
                if (_validates && _owner.TryGetTarget(out var owner)) owner.UpdateDataValidation(_property, type, error);
            }

            public void OnCompleted()
            {
                _subscription = null;
                if (_number != 0) FerroSlots.Next(_number, 3, null);
                Validated(BindingValueType.UnsetValue, null);
            }

            public void OnError(Exception error) => OnCompleted();

            public void Dispose()
            {
                if (System.Threading.Interlocked.Exchange(ref _number, 0) is not (not 0 and var number)) return;
                System.Threading.Interlocked.Exchange(ref _subscription, null)?.Dispose();
                FerroNative.Check(FerroSlots.End(number));
                FerroFreed.Take();
                Validated(BindingValueType.UnsetValue, null);
            }
        }

        internal void AddStyleFrame(StyleValueFrame frame)
        {
            (_styleFrames ??= new(4)).Add(frame);
            if (frame.IsActive) Show(frame);
        }

        internal void RemoveStyleFrame(StyleValueFrame frame)
        {
            if (_styleFrames?.Remove(frame) != true) return;
            frame.IsActive = false;
            frame.DeactivateAllBindings();
        }

        internal void UpdateStyleFrameActive(StyleValueFrame frame, bool active)
        {
            if (frame.IsActive == active) return;
            frame.IsActive = active;
            if (active) Show(frame);
            else frame.DeactivateAllBindings();
        }

        /// <summary>Gives FerroUI the values of a style; those of later styles with the same priority come after them.</summary>
        private void Show(StyleValueFrame frame)
        {
            foreach (var entry in frame.Entries) entry.Activate(this, frame.Priority);
            foreach (var later in _styleFrames!)
                if (later.IsActive && later.Priority == frame.Priority && later.Comes(after: frame))
                    foreach (var entry in later.Entries)
                        if (frame.Entries.Exists(one => ReferenceEquals(one.Property, entry.Property))) entry.Activate(this, later.Priority);
        }

        protected void RaisePropertyChanged<T>(DirectPropertyBase<T> property, T oldValue, T newValue)
        {
            var args = new AvaloniaPropertyChangedEventArgs<T>(this, property, new Optional<T>(oldValue), new BindingValue<T>(newValue), BindingPriority.LocalValue);
            RaiseChanged(property, args);
        }

        protected bool SetAndRaise<T>(DirectPropertyBase<T> property, ref T field, T value)
        {
            if (EqualityComparer<T>.Default.Equals(field, value)) return false;
            var old = field;
            field = value;
            SetDirectStoreValue(property, value);
            SyncPropertyToFerroTyped(property, old, value);
            RaisePropertyChanged(property, old, value);
            return true;
        }

        private void RaiseUntypedChanged(AvaloniaProperty property, object? oldValue, object? newValue, BindingPriority priority)
        {
            var args = property.CreateChangedEventArgs(this, oldValue, newValue, priority);
            RaiseChanged(property, args);
        }

        private void RaiseChanged(AvaloniaProperty property, AvaloniaPropertyChangedEventArgs args)
        {
            OnPropertyChangedCore(args);
            OnOwnPropertyChanged(args);
            OnPropertyChanged(args);
            property.NotifyChanged(args);
            _propertyChanged?.Invoke(this, args);
            _inpcHandler?.Invoke(this, new PropertyChangedEventArgs(property.Name));
            // An element the control did not take as its child is shown where FerroUI puts it.
            if (property.HoldsElement && args.NewValue is Visual { VisualParent: null } element) element.WatchAttachment();
        }

        /// <summary>Whether a virtual member is one an application wrote. The delegate names it, also where the names of members are not kept (Native AOT).</summary>
        private protected static bool IsOfApplication(Delegate member) => !OwnAssemblies.Contains(member.Method.DeclaringType!);

        /// <summary>Whether the class is one of an application that hears the changes of its properties.</summary>
        internal bool HearsInApplication => IsOfApplication((Action<AvaloniaPropertyChangedEventArgs>)OnPropertyChanged) || IsOfApplication((Action<AvaloniaPropertyChangedEventArgs>)OnPropertyChangedCore);

        protected virtual void OnPropertyChangedCore(AvaloniaPropertyChangedEventArgs change) { }
        protected virtual void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change) { }

        /// <summary>What a class of this package does with a change where the same class of Avalonia does not override
        /// <see cref="OnPropertyChanged"/>: a subclass compiled against Avalonia calls past such an override.</summary>
        private protected virtual void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change) { }
        protected virtual void UpdateDataValidation(AvaloniaProperty property, BindingValueType state, Exception? error) { }

        /// <summary>
        /// Fastest-path property synchronization to native FerroUI C ABI:
        /// 1. Bound `FerroSharedSignals` slot (lock-free shared memory, ~5 ns)
        /// 2. Precomputed v2 zero-parse binary setters (`Brush`, `Thickness`, `CornerRadius`, `BoxShadow`, `RenderTransform`, `Grid`, `Canvas`, `Image`, `Scroll`, `Path`)
        /// 3. Active `FerroSharedRing` batch (shared-memory command ring)
        /// 4. Direct function-pointer table `FerroNative.Api->Set*` (UTF-16 `SetStr16`, scalar, handle)
        /// </summary>
        internal void SyncPropertyToFerroTyped<T>(AvaloniaProperty prop, T oldValue, T value)
        {
            var handle = _ferroHandle;
            if (handle == 0 || IsSyncSuspended || !FerroNative.IsAvailable || IsAdopted(prop)) return;

            // Fast path 0: precomputed v2 binary native setters (zero string formatting/parsing!)
            var fast = prop.FastSyncKind;
            if (fast != FerroFastSyncKind.Generic)
            {
                if (typeof(T) == typeof(Thickness) && fast == FerroFastSyncKind.Thickness)
                {
                    var th = Unsafe.As<T, Thickness>(ref value);
                    FerroNative.SetThickness(handle, prop.FastSlot, th.Left, th.Top, th.Right, th.Bottom);
                    return;
                }
                if (typeof(T) == typeof(CornerRadius) && fast == FerroFastSyncKind.CornerRadius)
                {
                    var cr = Unsafe.As<T, CornerRadius>(ref value);
                    FerroNative.SetCornerRadius(handle, cr.TopLeft, cr.TopRight, cr.BottomRight, cr.BottomLeft);
                    return;
                }
                if (typeof(T) == typeof(double))
                {
                    double d = Unsafe.As<T, double>(ref value);
                    if (fast == FerroFastSyncKind.CanvasLeft) { FerroNative.CanvasSetPos(handle, d, double.NaN); return; }
                    if (fast == FerroFastSyncKind.CanvasTop) { FerroNative.CanvasSetPos(handle, double.NaN, d); return; }
                }
                if (typeof(T) == typeof(int))
                {
                    int iv = Unsafe.As<T, int>(ref value);
                    switch (fast)
                    {
                        case FerroFastSyncKind.GridRow: FerroNative.GridSetCell(handle, iv, -1, -1, -1); return;
                        case FerroFastSyncKind.GridColumn: FerroNative.GridSetCell(handle, -1, iv, -1, -1); return;
                        case FerroFastSyncKind.GridRowSpan: FerroNative.GridSetCell(handle, -1, -1, iv, -1); return;
                        case FerroFastSyncKind.GridColumnSpan: FerroNative.GridSetCell(handle, -1, -1, -1, iv); return;
                    }
                }
                if (typeof(T) == typeof(BoxShadows) && fast == FerroFastSyncKind.BoxShadow)
                {
                    var bs = Unsafe.As<T, BoxShadows>(ref value);
                    if (bs.Count == 1)
                    {
                        var s0 = bs[0];
                        FerroNative.SetBoxShadow(handle, s0.OffsetX, s0.OffsetY, s0.Blur, s0.Spread, s0.Color.ToUInt32(), s0.IsInset);
                        return;
                    }
                }
                SyncPropertyToFerro(prop, oldValue, value);
                return;
            }

            if (prop.FerroPropertyId <= 0) return;

            // Fast path 2: active shared-memory command ring batch (single field read when not batching)
            if (prop.ReportedBy is not null && prop.IsReportedBy(this) && (typeof(T) == typeof(double) || typeof(T) == typeof(int)))
            {
                FerroSharedRing.FlushIfPending();
                using (Writing(prop))
                {
                    if (typeof(T) == typeof(double)) FerroNative.SetF64(handle, prop.FerroPropertyId, Unsafe.As<T, double>(ref value));
                    else FerroNative.SetI64(handle, prop.FerroPropertyId, Unsafe.As<T, int>(ref value));
                }
                return;
            }

            var ring = BatchFor(prop);
            bool useRing = ring != null;

            if (typeof(T) == typeof(double))
            {
                double d = Unsafe.As<T, double>(ref value);
                if (useRing) ring!.EnqueueSetF64(handle, prop.FerroPropertyId, d);
                else FerroNative.SetF64(handle, prop.FerroPropertyId, d);
                return;
            }
            if (typeof(T) == typeof(bool))
            {
                bool b = Unsafe.As<T, bool>(ref value);
                if (useRing) ring!.EnqueueSetBool(handle, prop.FerroPropertyId, b);
                else FerroNative.SetBool(handle, prop.FerroPropertyId, b);
                return;
            }
            if (typeof(T) == typeof(int))
            {
                long i = Unsafe.As<T, int>(ref value);
                if (useRing) ring!.EnqueueSetI64(handle, prop.FerroPropertyId, i);
                else FerroNative.SetI64(handle, prop.FerroPropertyId, i);
                return;
            }
            if (typeof(T) == typeof(long))
            {
                long l = Unsafe.As<T, long>(ref value);
                if (useRing) ring!.EnqueueSetI64(handle, prop.FerroPropertyId, l);
                else FerroNative.SetI64(handle, prop.FerroPropertyId, l);
                return;
            }
            if (typeof(T) == typeof(string))
            {
                var s = Unsafe.As<T, string?>(ref value);
                if (useRing) ring!.EnqueueSetStr16(handle, prop.FerroPropertyId, s);
                else FerroNative.SetStr16(handle, prop.FerroPropertyId, s);
                return;
            }

            SyncPropertyToFerro(prop, oldValue, value);
        }

        /// <summary>The batch a write waits in. One to a property FerroUI changes too goes at once, after what waits:
        /// the answer is about the value .NET has then.</summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        private FerroSharedRing? BatchFor(AvaloniaProperty prop)
        {
            var ring = FerroSharedRing.ActiveBatchRing;
            if (ring is null || prop.ReportedBy is null || !prop.IsReportedBy(this)) return ring;
            FerroSharedRing.FlushIfPending();
            return null;
        }

        /// <summary>Gives FerroUI the default an application has for its class.</summary>
        internal virtual void SendDefault(AvaloniaProperty property, object? value)
        {
            SyncPropertyToFerro(property, null, value);
        }

        /// <summary>FerroUI has a new value already, or gets it in another way.</summary>
        private protected bool IsSyncSuspended;

        internal void SyncPropertyToFerro(AvaloniaProperty prop, object? oldValue, object? value)
        {
            var handle = _ferroHandle;
            if (handle == 0 || IsSyncSuspended || !FerroNative.IsAvailable || IsAdopted(prop)) return;

            var ring = BatchFor(prop);
            bool useRing = ring != null;

            // v2 zero-parse binary setters (handles null clearing & rich Avalonia media/transform/layout types!)
            switch (prop.FastSyncKind)
            {
                case FerroFastSyncKind.Brush when this is StyledElement && value is null or IImmutableSolidColorBrush || ReferenceEquals(value, AvaloniaProperty.UnsetValue):
                {
                    var paint = Media.NativeMedia.Paint(value as IBrush);
                    if (useRing) ring!.EnqueueSetSolidBrush(handle, prop.FastSlot, paint.Argb, isNull: paint.IsSet == 0);
                    else FerroNative.SetSolidBrush(handle, prop.FastSlot, paint.Argb, isNull: paint.IsSet == 0);
                    return;
                }
                case FerroFastSyncKind.Thickness when value is Thickness th:
                    FerroNative.SetThickness(handle, prop.FastSlot, th.Left, th.Top, th.Right, th.Bottom);
                    return;
                case FerroFastSyncKind.CornerRadius when value is CornerRadius cr:
                    FerroNative.SetCornerRadius(handle, cr.TopLeft, cr.TopRight, cr.BottomRight, cr.BottomLeft);
                    return;
                case FerroFastSyncKind.BoxShadow when value is BoxShadows { Count: 1 } bs:
                    if (bs.Count > 0)
                    {
                        var s0 = bs[0];
                        FerroNative.SetBoxShadow(handle, s0.OffsetX, s0.OffsetY, s0.Blur, s0.Spread, s0.Color.ToUInt32(), s0.IsInset);
                    }
                    return;
                case FerroFastSyncKind.TextTrimming:
                    FerroNative.SetTextTrimming(handle, (value as TextTrimming)?.FerroMode ?? 0);
                    return;
                case FerroFastSyncKind.GridRow when value is int r:
                    if (useRing) ring.EnqueueGridSetCell(handle, r, -1, -1, -1);
                    else FerroNative.GridSetCell(handle, r, -1, -1, -1);
                    return;
                case FerroFastSyncKind.GridColumn when value is int c:
                    if (useRing) ring.EnqueueGridSetCell(handle, -1, c, -1, -1);
                    else FerroNative.GridSetCell(handle, -1, c, -1, -1);
                    return;
                case FerroFastSyncKind.GridRowSpan when value is int rs:
                    if (useRing) ring.EnqueueGridSetCell(handle, -1, -1, rs, -1);
                    else FerroNative.GridSetCell(handle, -1, -1, rs, -1);
                    return;
                case FerroFastSyncKind.GridColumnSpan when value is int cs:
                    if (useRing) ring.EnqueueGridSetCell(handle, -1, -1, -1, cs);
                    else FerroNative.GridSetCell(handle, -1, -1, -1, cs);
                    return;
                case FerroFastSyncKind.CanvasLeft when value is double lx:
                    if (useRing) ring.EnqueueCanvasSetPos(handle, lx, double.NaN);
                    else FerroNative.CanvasSetPos(handle, lx, double.NaN);
                    return;
                case FerroFastSyncKind.CanvasTop when value is double ty:
                    if (useRing) ring.EnqueueCanvasSetPos(handle, double.NaN, ty);
                    else FerroNative.CanvasSetPos(handle, double.NaN, ty);
                    return;
                case FerroFastSyncKind.ScrollOffset when value is Vector off:
                    if (useRing) ring.EnqueueSetScrollOffset(handle, off.X, off.Y);
                    else FerroNative.ScrollSetOffset(handle, off.X, off.Y);
                    return;
                case FerroFastSyncKind.StrokeLineCap when value is PenLineCap plc:
                {
                    if (prop.FerroPropertyId > 0)
                        FerroNative.SetStr16(handle, prop.FerroPropertyId, plc.ToString());
                    return;
                }
            }

            if (prop.FerroPropertyId <= 0) return;
            var pid = prop.FerroPropertyId;
            // Null is a value where the default is another one, as of a check box with three states.
            if (value is null && Nullable.GetUnderlyingType(prop.PropertyType) is not null && prop.GetDefaultValueUntyped(GetType()) is not null)
            {
                if (useRing) ring!.EnqueueSetHandle(handle, pid, 0);
                else FerroNative.SetHandle(handle, pid, 0);
                return;
            }
            if (value is null || ReferenceEquals(value, AvaloniaProperty.UnsetValue))
            {
                if (useRing) ring!.EnqueueClear(handle, pid);
                else FerroNative.Clear(handle, pid);
                return;
            }

            switch (value)
            {
                case double d:
                    if (useRing) ring.EnqueueSetF64(handle, pid, d); else FerroNative.SetF64(handle, pid, d);
                    return;
                case float f:
                    if (useRing) ring.EnqueueSetF64(handle, pid, f); else FerroNative.SetF64(handle, pid, f);
                    return;
                case bool b:
                    if (useRing) ring.EnqueueSetBool(handle, pid, b); else FerroNative.SetBool(handle, pid, b);
                    return;
                case int i:
                    if (useRing) ring.EnqueueSetI64(handle, pid, i); else FerroNative.SetI64(handle, pid, i);
                    return;
                case long l:
                    if (useRing) ring.EnqueueSetI64(handle, pid, l); else FerroNative.SetI64(handle, pid, l);
                    return;
                case Enum e:
                    if (prop.FerroKind == FerroPropKind.Enum || prop.FerroKind == FerroPropKind.Parsed)
                    {
                        var en = e.ToString();
                        if (useRing) ring.EnqueueSetStr16(handle, pid, en); else FerroNative.SetStr16(handle, pid, en);
                    }
                    else
                    {
                        var ev = Convert.ToInt64(e, CultureInfo.InvariantCulture);
                        if (useRing) ring.EnqueueSetI64(handle, pid, ev); else FerroNative.SetI64(handle, pid, ev);
                    }
                    return;
                case string s:
                    if (useRing) ring.EnqueueSetStr16(handle, pid, s); else FerroNative.SetStr16(handle, pid, s);
                    return;
                case Avalonia.Animation.IPageTransition transition:
                    Avalonia.Animation.PageTransitions.Send(handle, pid, transition);
                    return;
                case char letter:
                    FerroNative.SetStr16(handle, pid, letter == 0 ? "" : letter.ToString());
                    return;
                case AvaloniaObject or Media.Imaging.Bitmap or IBrush and not ISolidColorBrush or IPen or IDashStyle or IEffect when Media.NativeMedia.HandleOf(value) is not 0 and var known:
                    if (useRing) ring!.EnqueueSetHandle(handle, pid, known); else FerroNative.SetHandle(handle, pid, known);
                    return;
                case Input.Cursor { Picture: null } cursor:
                    FerroNative.SetStr16(handle, pid, cursor.ToString());
                    return;
                case Input.Cursor { Picture: { } picture } cursor:
                    FerroImports.SetCursor(handle, picture.FerroHandle, cursor.HotSpot.X, cursor.HotSpot.Y);
                    return;
                case Styling.ThemeVariant { Key: string variant }:
                    FerroNative.SetStr16(handle, pid, variant);
                    return;
                case Media.INativeIcon icon:
                    FerroImports.SetIcon(handle, pid, icon.Bitmap.FerroHandle);
                    return;
                case IEnumerable<double> dashes when this is not Media.DashStyle:
                    Media.MediaParts.Set(this, dashes);
                    return;
                case ISolidColorBrush sb:
                {
                    var cs = sb.Color.ToString();
                    if (useRing) ring.EnqueueSetStr16(handle, pid, cs); else FerroNative.SetStr16(handle, pid, cs);
                    return;
                }
                case Color c:
                {
                    var cs = c.ToString();
                    if (useRing) ring.EnqueueSetStr16(handle, pid, cs); else FerroNative.SetStr16(handle, pid, cs);
                    return;
                }
                case Thickness th:
                {
                    var ts = th.ToString();
                    if (useRing) ring.EnqueueSetStr16(handle, pid, ts); else FerroNative.SetStr16(handle, pid, ts);
                    return;
                }
                case CornerRadius cr:
                {
                    var cs = cr.ToString();
                    if (useRing) ring.EnqueueSetStr16(handle, pid, cs); else FerroNative.SetStr16(handle, pid, cs);
                    return;
                }
                case FontFamily ff:
                    if (useRing) ring.EnqueueSetStr16(handle, pid, ff.NativeName); else FerroNative.SetStr16(handle, pid, ff.NativeName);
                    return;
                default:
                    // A number of a property is that of its name, whose first class may have values of another kind.
                    if ((prop.FerroKind is FerroPropKind.String or FerroPropKind.Parsed || value is decimal or DateTime or DateTimeOffset or TimeSpan) && TextOf(value) is { } text)
                    {
                        if (useRing) ring.EnqueueSetStr16(handle, pid, text); else FerroNative.SetStr16(handle, pid, text);
                    }
                    return;
            }
        }

        /// <summary>The text FerroUI reads a value from, as markup has it; null for one only .NET knows.</summary>
        internal static string? TextOf(object value)
        {
            if (value is ITransform transform) value = transform.Value;
            return value switch
            {
                Matrix m => string.Create(CultureInfo.InvariantCulture, $"matrix({m.M11},{m.M12},{m.M21},{m.M22},{m.M31},{m.M32})"),
                IEnumerable<Point> points => string.Join(" ", points.Select(static p => string.Create(CultureInfo.InvariantCulture, $"{p.X},{p.Y}"))),
                // The same in every culture, as FerroUI reads it with its own.
                DateTime or DateTimeOffset => ((IFormattable)value).ToString("o", CultureInfo.InvariantCulture),
                IFormattable formattable => formattable.ToString(null, CultureInfo.InvariantCulture),
                ValueType => value.ToString(),
                _ => null,
            };
        }

        private bool IsDataValidationEnabled(AvaloniaProperty property)
            => property.GetMetadata(GetType()).EnableDataValidation == true;

        private void NotifyDataValidation(AvaloniaProperty property, BindingValueType state, Exception? error)
        {
            if (IsDataValidationEnabled(property))
                UpdateDataValidation(property, state, error);
        }

        internal static bool TryConvertForSetValue(object? value, Type targetType, out object? converted)
        {
            if (value is null)
            {
                converted = null;
                return !targetType.IsValueType || Nullable.GetUnderlyingType(targetType) != null;
            }
            if (targetType.IsInstanceOfType(value))
            {
                converted = value;
                return true;
            }
            var underlying = Nullable.GetUnderlyingType(targetType) ?? targetType;
            if (underlying.IsInstanceOfType(value))
            {
                converted = value;
                return true;
            }
            var srcType = value.GetType();
            if (TryImplicitNumericConversion(value, srcType, underlying, out converted))
                return true;
            // Check user-defined op_Implicit on source or target type
            foreach (var candidateType in new[] { srcType, underlying })
            {
                foreach (var m in candidateType.GetMethods(System.Reflection.BindingFlags.Public | System.Reflection.BindingFlags.Static))
                {
                    if (m.Name != "op_Implicit") continue;
                    var ps = m.GetParameters();
                    if (ps.Length == 1 && ps[0].ParameterType.IsAssignableFrom(srcType) && underlying.IsAssignableFrom(m.ReturnType))
                    {
                        converted = m.Invoke(null, new[] { value });
                        return true;
                    }
                }
            }
            converted = null;
            return false;
        }

        private static bool TryImplicitNumericConversion(object value, Type src, Type dst, out object? converted)
        {
            converted = null;
            if (dst == typeof(double) && src is { } && (src == typeof(float) || src == typeof(int) || src == typeof(uint) || src == typeof(long) || src == typeof(ulong) || src == typeof(short) || src == typeof(ushort) || src == typeof(byte) || src == typeof(sbyte)))
            {
                converted = Convert.ToDouble(value, CultureInfo.InvariantCulture);
                return true;
            }
            if (dst == typeof(float) && (src == typeof(int) || src == typeof(uint) || src == typeof(long) || src == typeof(ulong) || src == typeof(short) || src == typeof(ushort) || src == typeof(byte) || src == typeof(sbyte)))
            {
                converted = Convert.ToSingle(value, CultureInfo.InvariantCulture);
                return true;
            }
            if (dst == typeof(decimal) && (src == typeof(int) || src == typeof(uint) || src == typeof(long) || src == typeof(ulong) || src == typeof(short) || src == typeof(ushort) || src == typeof(byte) || src == typeof(sbyte)))
            {
                converted = Convert.ToDecimal(value, CultureInfo.InvariantCulture);
                return true;
            }
            if (dst == typeof(long) && (src == typeof(int) || src == typeof(uint) || src == typeof(short) || src == typeof(ushort) || src == typeof(byte) || src == typeof(sbyte)))
            {
                converted = Convert.ToInt64(value, CultureInfo.InvariantCulture);
                return true;
            }
            if (dst == typeof(int) && (src == typeof(short) || src == typeof(ushort) || src == typeof(byte) || src == typeof(sbyte)))
            {
                converted = Convert.ToInt32(value, CultureInfo.InvariantCulture);
                return true;
            }
            return false;
        }

        public BindingExpressionBase Bind(AvaloniaProperty property, BindingBase binding)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (binding is null) throw new ArgumentNullException(nameof(binding));
            var expression = binding.CreateExpression(this, property);
            AttachBinding(property, expression);
            return expression;
        }

        public IDisposable Bind(AvaloniaProperty property, IObservable<object?> source, BindingPriority priority = BindingPriority.LocalValue)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (source is null) throw new ArgumentNullException(nameof(source));
            return property.RouteBind(this, source, priority);
        }

        private ValueSource<T> Open<T>(StyledProperty<T> property, object? source, BindingPriority priority)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (source is null) throw new ArgumentNullException(nameof(source));
            ValidatePriority(priority);
            var opened = new ValueSource<T>(this, property, priority);
            if (priority == BindingPriority.LocalValue) AttachBinding(property, opened);
            return opened;
        }

        public IDisposable Bind<T>(StyledProperty<T> property, IObservable<T> source, BindingPriority priority = BindingPriority.LocalValue)
            => Open(property, source, priority) is var opened ? opened.From(source.Subscribe(opened)) : opened;
        public IDisposable Bind<T>(StyledProperty<T> property, IObservable<BindingValue<T>> source, BindingPriority priority = BindingPriority.LocalValue)
            => Open(property, source, priority) is var opened ? opened.From(source.Subscribe(opened)) : opened;
        public IDisposable Bind<T>(StyledProperty<T> property, IObservable<object?> source, BindingPriority priority = BindingPriority.LocalValue)
            => Open(property, source, priority) is var opened ? opened.From(source.Subscribe(new ValueSource<T>.Untyped(opened))) : opened;

        public IDisposable Bind<T>(DirectPropertyBase<T> property, IObservable<T> source) => BindDirect(property, source, static (value, _) => new BindingValue<T>(value));
        public IDisposable Bind<T>(DirectPropertyBase<T> property, IObservable<BindingValue<T>> source) => BindDirect(property, source, static (value, _) => value);
        public IDisposable Bind<T>(DirectPropertyBase<T> property, IObservable<object?> source) => BindDirect(property, source, static (value, _) => BindingValue<T>.FromUntyped(value));

        private IDisposable BindDirect<T, TSource>(DirectPropertyBase<T> property, IObservable<TSource> source, Func<TSource, object?, BindingValue<T>> read)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (source is null) throw new ArgumentNullException(nameof(source));
            if (property.IsReadOnly && !OwnAssemblies.Contains(property.OwnerType)) throw new ArgumentException($"The property {property.Name} is readonly.");
            var binding = new DirectBinding<T, TSource>(this, property, read);
            AttachBinding(property, binding);
            binding.Subscription = source.Subscribe(binding);
            return binding;
        }

        private sealed class DirectBinding<T, TSource>(AvaloniaObject owner, DirectPropertyBase<T> property, Func<TSource, object?, BindingValue<T>> read) : IDisposable, IObserver<TSource>
        {
            private readonly WeakReference<AvaloniaObject> _owner = new(owner);
            private bool _ended;
            public IDisposable? Subscription { get; set { field = value; if (_ended) value?.Dispose(); } }

            public void OnNext(TSource source)
            {
                if (_ended || !_owner.TryGetTarget(out var target)) return;
                var value = read(source, null);
                if (value.Type == BindingValueType.DoNothing) return;
                if (value.HasValue) property.InvokeSetter(target, value.Value);
                else if (value.Type != BindingValueType.DataValidationError) property.InvokeSetter(target, property.GetUnsetValue(target));
                target.NotifyDataValidation(property, value.Type, value.Error);
            }

            public void OnCompleted() => Dispose();
            public void OnError(Exception error) => Dispose();
            public void Dispose()
            {
                if (_ended) return;
                _ended = true;
                Subscription?.Dispose();
                if (_owner.TryGetTarget(out var target)) target.NotifyDataValidation(property, BindingValueType.UnsetValue, null);
            }
        }

        /// <summary>Gives a property what a binding expression has; without a value it has its default one, not what it inherits or has by a
        /// lower priority.</summary>
        internal void ApplyExpressionValue(AvaloniaProperty property, object? value, BindingPriority priority) => Apply(property, value, priority, isExpression: true);
        internal void ApplyUntypedBindingValueInternal(AvaloniaProperty property, object? value, BindingPriority priority) => Apply(property, value, priority, isExpression: false);

        private void Apply(AvaloniaProperty property, object? value, BindingPriority priority, bool isExpression)
        {
            if (ReferenceEquals(value, BindingOperations.DoNothing)) return;
            var notification = value as BindingNotification;
            var type = notification?.ErrorType switch { BindingErrorType.Error => BindingValueType.BindingError, BindingErrorType.DataValidationError => BindingValueType.DataValidationError, _ => BindingValueType.Value };
            var error = notification?.Error;
            if (notification is not null) value = notification.HasValue ? notification.Value : AvaloniaProperty.UnsetValue;
            object? converted = null;
            bool hasValue = !ReferenceEquals(value, AvaloniaProperty.UnsetValue) && TryConvertForBinding(value, property, out converted);
            if (!hasValue && type == BindingValueType.Value)
                (type, error) = ReferenceEquals(value, AvaloniaProperty.UnsetValue) ? (BindingValueType.UnsetValue, null)
                    : (BindingValueType.BindingError, new InvalidCastException($"Unable to convert '{value ?? "(null)"}' to '{property.PropertyType.Name}'."));
            if (hasValue) property.RouteSetValue(this, property.AllowedUntyped(this, converted), priority);
            else if (type != BindingValueType.DataValidationError)
            {
                if (isExpression || property.IsDirect) property.RouteSetValue(this, property.GetDefaultValueUntyped(GetType()), priority);
                else if (priority == BindingPriority.LocalValue) property.RouteClearValue(this);
            }
            NotifyDataValidation(property, type, error);
        }

        private static bool TryConvertForBinding(object? value, AvaloniaProperty property, out object? converted)
        {
            if (property.IsValidValue(value))
            {
                converted = value;
                return true;
            }
            if (TryConvertForSetValue(value, property.PropertyType, out converted) && property.IsValidValue(converted))
                return true;
            if (value is null)
            {
                converted = null;
                return false;
            }
            var targetType = property.PropertyType;
            var underlying = Nullable.GetUnderlyingType(targetType) ?? targetType;
            try
            {
                var tc = System.ComponentModel.TypeDescriptor.GetConverter(underlying);
                if (tc != null && tc.CanConvertFrom(value.GetType()))
                {
                    var res = tc.ConvertFrom(null, System.Globalization.CultureInfo.InvariantCulture, value);
                    if (property.IsValidValue(res))
                    {
                        converted = res;
                        return true;
                    }
                }
                var srcTc = System.ComponentModel.TypeDescriptor.GetConverter(value.GetType());
                if (srcTc != null && srcTc.CanConvertTo(underlying))
                {
                    var res = srcTc.ConvertTo(null, System.Globalization.CultureInfo.InvariantCulture, value, underlying);
                    if (property.IsValidValue(res))
                    {
                        converted = res;
                        return true;
                    }
                }
                var fc = FerroTypeConverter.Convert(value, targetType);
                if (property.IsValidValue(fc))
                {
                    converted = fc;
                    return true;
                }
            }
            catch
            {
            }
            converted = null;
            return false;
        }

        private void AttachBinding(AvaloniaProperty property, IDisposable sub)
        {
            _bindings ??= new Dictionary<int, IDisposable>(4);
            if (_bindings.TryGetValue(property.Id, out var old)) old.Dispose();
            _bindings[property.Id] = sub;
        }

        internal Data.BindingExpressionBase? GetBindingExpressionBaseInternal(AvaloniaProperty property)
        {
            if (_bindings is not null && _bindings.TryGetValue(property.Id, out var bound) && bound is Data.BindingExpressionBase local) return local;
            foreach (var frame in _styleFrames ?? [])
                if (frame.IsActive && frame.Entries.Find(entry => ReferenceEquals(entry.Property, property))?.ActiveBinding is Data.BindingExpressionBase styled) return styled;
            return null;
        }

        internal sealed class UntypedPropertyChangedEventArgs(AvaloniaObject sender, AvaloniaProperty prop, object? oldVal, object? newVal, BindingPriority prio)
            : AvaloniaPropertyChangedEventArgs(sender, prio)
        {
            protected override AvaloniaProperty GetProperty() => prop;
            protected override object? GetOldValue() => oldVal;
            protected override object? GetNewValue() => newVal;
        }

        internal sealed class AnonymousObserver<T>(Action<T> onNext) : IObserver<T>
        {
            public void OnCompleted() { }
            public void OnError(Exception error) { }
            public void OnNext(T value) => onNext(value);
        }
    }

    internal enum StyleFrameKind
    {
        Theme = 0,
        TemplatedParentTheme = 1,
        Style = 2,
    }

    internal sealed class StyleSetterEntry(AvaloniaProperty property, object? rawValue)
    {
        public AvaloniaProperty Property { get; } = property;
        public object? RawValue { get; } = rawValue;
        public IDisposable? ActiveBinding { get; private set; }

        public void Activate(AvaloniaObject target, BindingPriority priority)
        {
            Deactivate();
            if (RawValue is BindingBase binding) { ActiveBinding = binding.CreateExpression(target, Property, priorityOverride: priority); return; }
            var value = RawValue is Styling.ITemplate template && (Property.PropertyType == typeof(object) || !Property.PropertyType.IsAssignableFrom(template.GetType())) ? template.Build() : RawValue;
            ActiveBinding = Property.RouteSetValue(target, value, priority);
        }

        public void Deactivate()
        {
            var active = ActiveBinding;
            ActiveBinding = null;
            active?.Dispose();
        }
    }

    internal sealed class StyleValueFrame(BindingPriority priority, StyleFrameKind kind, List<StyleSetterEntry> entries, bool isActive)
    {
        private static long s_nextOrder;
        private readonly long _order = System.Threading.Interlocked.Increment(ref s_nextOrder);

        public BindingPriority Priority { get; } = priority;
        public StyleFrameKind Kind { get; } = kind;
        public bool IsActive { get; set; } = isActive;
        public List<StyleSetterEntry> Entries { get; } = entries;
        public bool Comes(StyleValueFrame after) => Kind != after.Kind ? Kind > after.Kind : _order > after._order;

        public void DeactivateAllBindings()
        {
            foreach (var entry in Entries) entry.Deactivate();
        }
    }

    public static partial class AvaloniaObjectExtensions
    {
        public static IDisposable Bind<T>(this AvaloniaObject target, AvaloniaProperty<T> property, IObservable<BindingValue<T>> source, BindingPriority priority = BindingPriority.LocalValue)
        {
            if (target is null) throw new ArgumentNullException(nameof(target));
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (source is null) throw new ArgumentNullException(nameof(source));
            if (property is StyledProperty<T> styled) return target.Bind(styled, source, priority);
            if (property is DirectPropertyBase<T> direct) return target.Bind(direct, source);
            throw new NotSupportedException($"Unsupported property type '{property.GetType()}'.");
        }

        public static IDisposable Bind<T>(this AvaloniaObject target, AvaloniaProperty<T> property, IObservable<T> source, BindingPriority priority = BindingPriority.LocalValue)
        {
            if (target is null) throw new ArgumentNullException(nameof(target));
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (source is null) throw new ArgumentNullException(nameof(source));
            if (property is StyledProperty<T> styled) return target.Bind(styled, source, priority);
            if (property is DirectPropertyBase<T> direct) return target.Bind(direct, source);
            throw new NotSupportedException($"Unsupported property type '{property.GetType()}'.");
        }

        public static BindingBase ToBinding<T>(this IObservable<T> source)
        {
            if (source is null) throw new ArgumentNullException(nameof(source));
            return new ObservableBinding<T>(source);
        }

        public static T GetValue<T>(this AvaloniaObject target, AvaloniaProperty<T> property)
        {
            var v = target.GetValue((AvaloniaProperty)property);
            return v is T tv ? tv : default!;
        }

        public static IObservable<object?> GetObservable(this AvaloniaObject o, AvaloniaProperty property) =>
            new PropertyObservable<object?>(o, property, v => v);

        public static IObservable<T> GetObservable<T>(this AvaloniaObject o, AvaloniaProperty<T> property) =>
            new PropertyObservable<T>(o, property, v => v is T tv ? tv : default!);

        public static IObservable<AvaloniaPropertyChangedEventArgs> GetPropertyChangedObservable(this AvaloniaObject o, AvaloniaProperty property) =>
            new PropertyChangedObservable(o, property);

        public static IDisposable AddClassHandler<TTarget>(this IObservable<AvaloniaPropertyChangedEventArgs> observable, Action<TTarget, AvaloniaPropertyChangedEventArgs> action)
            where TTarget : AvaloniaObject =>
            observable.Subscribe(new AvaloniaObject.AnonymousObserver<AvaloniaPropertyChangedEventArgs>(e =>
            {
                if (e.Sender is TTarget t) action(t, e);
            }));

        public static IDisposable AddClassHandler<TTarget, TValue>(this IObservable<AvaloniaPropertyChangedEventArgs<TValue>> observable, Action<TTarget, AvaloniaPropertyChangedEventArgs<TValue>> action)
            where TTarget : AvaloniaObject =>
            observable.Subscribe(new AvaloniaObject.AnonymousObserver<AvaloniaPropertyChangedEventArgs<TValue>>(e =>
            {
                if (e.Sender is TTarget t) action(t, e);
            }));

        private sealed class PropertyObservable<T>(AvaloniaObject target, AvaloniaProperty prop, Func<object?, T> project) : IObservable<T>
        {
            public IDisposable Subscribe(IObserver<T> observer)
            {
                observer.OnNext(project(target.GetValue(prop)));
                EventHandler<AvaloniaPropertyChangedEventArgs> handler = (_, e) =>
                {
                    if (e.Property == prop) observer.OnNext(project(e.NewValue));
                };
                target.AddPropertyListener(handler, prop);
                return new Unsub(() => target.RemovePropertyListener(handler));
            }
        }

        private sealed class PropertyChangedObservable(AvaloniaObject target, AvaloniaProperty prop) : IObservable<AvaloniaPropertyChangedEventArgs>
        {
            public IDisposable Subscribe(IObserver<AvaloniaPropertyChangedEventArgs> observer)
            {
                EventHandler<AvaloniaPropertyChangedEventArgs> handler = (_, e) =>
                {
                    if (e.Property == prop) observer.OnNext(e);
                };
                target.AddPropertyListener(handler, prop);
                return new Unsub(() => target.RemovePropertyListener(handler));
            }
        }

        private sealed class Unsub(Action dispose) : IDisposable
        {
            public void Dispose() => dispose();
        }
    }
}
