#nullable enable
using System.Buffers;
using System.Numerics;

namespace Avalonia
{
    /// <summary>An object with properties. FerroUI keeps the values, with their priorities, sources, coercion and inheritance (<c>store.rs</c>);
    /// this class reads them in the memory of FerroUI, writes them with one call, and tells the changes FerroUI reports.</summary>
    public partial class AvaloniaObject : IFerroHolder
    {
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
        /// <summary>What both sides know of this object (<see cref="FerroRecord"/>); 0 for one FerroUI has made.</summary>
        private protected nint NativeRecord => _record;
        /// <summary>The objects that are values of this one: FerroUI has their places.</summary>
        private FerroHeld _held;
        private Rare? _rare;

        /// <summary>What few objects have.</summary>
        private sealed class Rare
        {
            public Dictionary<int, object?>? DirectValues;
            public Dictionary<int, IDisposable>? Bindings;
            public PropertyChangedEventHandler? Listeners;
            /// <summary>How many listeners that may outlive who they are for were added since the last of them were taken away.</summary>
            public int MayOutlive;
        }

        public AvaloniaObject()
        {
            InitializeNativeHandle();
        }

        /// <summary>The element left the tree, or came back: one that left may wait for the collector.</summary>
        private protected void SetLeftTree(bool left) => FerroElements.SetLeft(_record, left);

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

        /// <summary>Makes the object of FerroUI: a type of FerroUI stands for each class of .NET.</summary>
        protected virtual ulong CreateNativeFerroHandle()
        {
            if (!FerroNative.IsAvailable) return 0;
            FerroNative.EnsureUiInitialized();
            ref readonly var made = ref FerroClasses.Make(this);
            (_address, _record) = (made.Object, made.Record);
            _weak = FerroChanges.DataOf(_record);
            return made.Handle;
        }

        [ThreadStatic] private static ulong s_existing;
        /// <summary>How many threads make an object for one of FerroUI: none most of the time, which this finds without a look at the thread.</summary>
        private static int s_existingCount;
        /// <summary>FerroUI made the element, and gives it its look.</summary>
        private protected bool _isOfFerro;
        /// <summary>FerroUI made the element: it may have given it values.</summary>
        private bool _isMadeInFerro;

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
            System.Threading.Interlocked.Increment(ref s_existingCount);
            try
            {
                var made = make();
                _ = made.FerroHandle;
                (made._isOfFerro, made._isMadeInFerro) = (hasLook, true);
                (made as Visual)?.EnsureElement();
                return made;
            }
            finally
            {
                s_existing = 0;
                System.Threading.Interlocked.Decrement(ref s_existingCount);
            }
        }

        private void InitializeNativeHandle()
        {
            if (_handleInitialized) return;
            _handleInitialized = true;
            if (!FerroNative.IsAvailable) return;
            ulong handle = 0;
            if (s_existingCount != 0 && s_existing != 0) (handle, s_existing) = (s_existing, 0);
            else handle = CreateNativeFerroHandle();
            if (handle == 0) throw new InvalidOperationException($"FerroUI has no object for {GetType()}.");
            _ferroHandle = handle;
            if (_record == 0)
            {
                _weak = FerroWeak.For(this);
                FerroElements.Add(GCHandle.ToIntPtr(_weak), handle, 0);
                _address = FerroSlots.AddressOf(handle);
            }
            OnNativeObjectCreated(handle);
            OnNativeHandleCreated(handle);
        }

        /// <summary>The handle for a property of FerroUI that takes what this object is there; 0 for one FerroUI keeps values for only.</summary>
        internal ulong Counterpart => IsCounterpart ? _ferroHandle : 0;
        private protected virtual bool IsCounterpart => FerroClasses.Of(GetType()) != FerroClasses.Of(typeof(AvaloniaObject));

        /// <summary>FerroUI knew what the class overrides when it made the object.</summary>
        private protected unsafe bool IsMadeKnown => _record != 0 && ((FerroRecord*)_record)->IsKnown;

        /// <summary>How many times the initialization of the element has begun and not ended: the count is FerroUI's.</summary>
        private protected ref int InitCount => ref _address != 0 ? ref FerroSlots.InitCount(_address) : ref s_initCount;
        [ThreadStatic] private static int s_initCount;

        /// <summary>FerroUI initializes the element: what waits for that, as the coercion of a range, is done.</summary>
        private protected void InitializeInFerro()
        {
            if (_address != 0) FerroNative.Check(FerroClasses.Initialized(_address));
        }

        /// <summary>The address for a call: without an object of FerroUI there are no values.</summary>
        private protected nint Address => _address != 0 ? _address : throw new InvalidOperationException($"FerroUI is not there, so {GetType()} has no values.");

        protected virtual void OnNativeHandleCreated(ulong handle) { }

        /// <summary>As <see cref="OnNativeHandleCreated"/>, for what is no element of the tree.</summary>
        private protected virtual void OnNativeObjectCreated(ulong handle) { }

        public Dispatcher Dispatcher => Dispatcher.UIThread;
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        private void VerifyAccessIfStrict()
        {
            if (!FerroNative.IsUiThread) VerifyAccess();
        }

        protected internal AvaloniaObject? InheritanceParent
        {
            get => _inheritanceParent;
            set
            {
                if (ReferenceEquals(_inheritanceParent, value)) return;
                if (_address != 0) FerroNative.Check(FerroSlots.Inherit(_address, value?._address ?? 0));
                TakeInheritanceParent(value);
            }
        }

        /// <summary>The object inherits from another one: FerroUI knows that already, or finds it by itself.</summary>
        private protected void TakeInheritanceParent(AvaloniaObject? value)
        {
            _inheritanceParent = value;
            OnInheritanceParentChanged();
        }

        protected virtual void OnInheritanceParentChanged() { }

        public BindingBase this[IndexerDescriptor binding]
        {
            get => binding?.Property is { } property
                ? new CompiledBinding(property.Path) { Source = this, Mode = binding.Mode, Priority = binding.Priority }
                : throw new ArgumentException("The IndexerDescriptor has no property.");
            set
            {
                if (binding?.Property != null && value != null)
                    Bind(binding.Property, value);
            }
        }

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

        private void HearAll() => Hear(ulong.MaxValue, uint.MaxValue);

        /// <summary>Somebody listens to the properties with these marks: their changes are told, one by one.</summary>
        private void Hear(ulong properties, uint high)
        {
            if (_record != 0) FerroChanges.Hear(_record, properties, high);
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
            // Who sets a direct property tells its change itself.
            if (!property.IsDirect) Hear(property);
            _propertyChanged += handler;
        }

        private protected void Hear(AvaloniaProperty property) => Hear(1UL << (int)property.Slot.Id, 1U << (int)(property.Slot.Id >> 6));

        internal void RemovePropertyListener(EventHandler<AvaloniaPropertyChangedEventArgs> handler) => _propertyChanged -= handler;

        /// <summary>As the other, for a listener that may outlive who it is for: when the listeners have become twice as many, those that are left
        /// (<paramref name="isLeft"/>) go, which keeps them as many as those of who lives, at a constant cost for each.</summary>
        internal void AddPropertyListener(EventHandler<AvaloniaPropertyChangedEventArgs> handler, AvaloniaProperty property, Func<Delegate, bool> isLeft)
        {
            var rare = _rare ??= new();
            if (++rare.MayOutlive > 4 && System.Numerics.BitOperations.IsPow2(rare.MayOutlive) && _propertyChanged is { } all)
            {
                rare.MayOutlive = 1;
                foreach (var one in Delegate.EnumerateInvocationList(all))
                    if (!isLeft(one)) rare.MayOutlive++;
                    else _propertyChanged -= one;
            }
            AddPropertyListener(handler, property);
        }

        event PropertyChangedEventHandler? INotifyPropertyChanged.PropertyChanged
        {
            add { HearAll(); (_rare ??= new()).Listeners += value; }
            remove { if (_rare is { } rare) rare.Listeners -= value; }
        }

        internal bool TryGetDirectStoreValue<T>(AvaloniaProperty prop, out T value)
        {
            if (_rare?.DirectValues is { } values && values.TryGetValue(prop.Id, out var raw))
            {
                value = raw is T tv ? tv : default!;
                return true;
            }
            value = default!;
            return false;
        }

        internal void SetDirectStoreValue<T>(AvaloniaProperty prop, T value)
        {
            ((_rare ??= new()).DirectValues ??= new(4))[prop.Id] = value;
        }

        // ---- Values ------------------------------------------------------------------------------------------------------

        ref FerroHeld IFerroHolder.Held => ref _held;
        private nint Holder => GCHandle.ToIntPtr(_weak);
        internal nint WeakHandle => Holder;
        /// <summary>The handle in FerroUI, 0 before there is one: it does not change after.</summary>
        internal ulong KnownFerroHandle => _ferroHandle;
        internal nint NativeAddress => Address;

        /// <summary>A value in the form it crosses in as one of .NET: an object lies here, or with the one that gave it.</summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal unsafe T FromForm<T>(StyledProperty<T> property, void* value)
            => !StyledProperty<T>.HasObjects ? Unsafe.ReadUnaligned<T>(value) : Object(property, (FerroObjectForm*)value);

        private unsafe T Object<T>(StyledProperty<T> property, FerroObjectForm* form)
        {
            if (form == null || form->Number == 0) return property.GetDefaultValue(this);
            var held = property.IsElement ? ElementOf(*form) : _held.Read(in *form, Holder);
            return held is Media.ValueInFerro ? Media.ValueInFerro.Read<T>(this, property) : held is T typed ? typed : default!;
        }

        /// <summary>Whether FerroUI has the value itself, which it animates.</summary>
        internal unsafe bool IsInFerro(void* form) => form != null && ((FerroObjectForm*)form)->Number != 0 && _held.Read(in *(FerroObjectForm*)form, Holder) is Media.ValueInFerro;

        private static object? ElementOf(FerroObjectForm form) => form.Serial != 0 ? GCHandle.FromIntPtr((nint)form.Serial).Target : null;

        public unsafe T GetValue<T>(StyledProperty<T> property)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            ref readonly var slot = ref property.Slot;
            byte* value = FerroSlots.Find(_address, slot.Id, out bool elsewhere);
            if (typeof(T) == typeof(decimal) || typeof(T) == typeof(decimal?) || typeof(T) == typeof(bool?)) return ReadElsewhere(property);
            return value != null ? StyledProperty<T>.HasObjects ? property.IsElement ? ReadElsewhere(property) : Object(property, *(FerroObjectForm**)value) : Unsafe.ReadUnaligned<T>(value) : elsewhere || property._inherits && *slot.Holders != 0 ? ReadElsewhere(property, !elsewhere)
                : StyledProperty<T>.HasObjects && _isMadeInFerro ? property.OfFerro(this) : property.GetDefaultValue(this);
        }

        /// <summary>A value that is in no slot of this object: one it inherits, one of a style or an animation, or one too many.</summary>
        [MethodImpl(MethodImplOptions.NoInlining)]
        private unsafe T ReadElsewhere<T>(StyledProperty<T> property, bool isInherited = false)
        {
            if (isInherited) return FerroSlots.Inherited(Address, in property.Slot) is var seen && seen != null ? FromForm(property, seen) : property.GetDefaultValue(this);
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
            return !property.IsDirect && FerroSlots.MayHave(Address, property.Slot.Id) && (StateOf(property) & 512) != 0;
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
            if (!current && WritesShared(property, value)) return;
            if (!StyledProperty<T>.HasObjects)
            {
                FerroNative.Check(FerroSlots.Write(Address, slot.Address, slot.Kind, StyledProperty<T>.ToSlot(value, slot.Kind, room), current));
                return;
            }
            *(FerroObjectForm*)room = property.FormOf(this, value);
            if (property.OwnKind != 0 && !current && WritesBoth(property, value, *(FerroObjectForm*)room)) return;
            FerroNative.Check(FerroSlots.Write(Address, slot.Address, slot.Kind, room, current));
            GC.KeepAlive(value);
            FerroFreed.Take();
            if (property.IsElement) OnElementWritten();
        }

        /// <summary>Writes a value where both sides have it, unless FerroUI has to hear of it at once. Who hears it in .NET is told here.</summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal bool WritesShared<T>(StyledProperty<T> property, T value)
        {
            if (_record == 0) return false;
            ref readonly var slot = ref property.Slot;
            if (!FerroChanges.IsUnwatched(_record, slot.Id, out int type) || property.AnswerFor(this, _address, type) is not (>= 0 and var answer)) return false;
            return StyledProperty<T>.HasObjects || AvaloniaProperty.IsTold(answer) || FerroChanges.IsHeard(_record, slot.Id)
                ? WritesAndTells(property, value, answer) : WritesNumbers(property, value, answer);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        private unsafe bool WritesNumbers<T>(StyledProperty<T> property, T value, long answer)
        {
            ulong* room = stackalloc ulong[4];
            StyledProperty<T>.ToSlot(value, property.Slot.Kind, room);
            // A number that is no member of an enumeration of FerroUI is refused there.
            if (typeof(T).IsEnum && property.Slot.Kind == 1 && *room >= FerroChanges.MembersOf(answer)) return false;
            return FerroChanges.Write(_address, _record, property.Slot.Id, answer, room, StyledProperty<T>.SlotSize);
        }

        /// <summary>As <see cref="WritesShared"/>, for an object, which takes the place of the one before, and for a change somebody hears.</summary>
        private unsafe bool WritesAndTells<T>(StyledProperty<T> property, T value, long answer)
        {
            uint id = property.Slot.Id;
            FerroObjectForm* place = null;
            if (StyledProperty<T>.HasObjects && (value is null || (place = FerroSlots.FindPlace(_address, id)) == null || property.NeedsSync && !TakesSync(property))) return false;
            var old = GetValue(property);
            bool isSame = EqualityComparer<T>.Default.Equals(old, value);
            if (place == null) { if (!WritesNumbers(property, value, answer)) return false; }
            else if (!isSame)
            {
                if (!_held.Replace(place, value!, Holder)) return false;
                FerroChanges.Replaced(_address, _record, answer);
            }
            if (isSame) return true;
            if (property.NeedsSync && !GivesBeside(property, value, null)) SyncPropertyToFerro(property, old, value);
            if (AvaloniaProperty.IsTold(answer) || FerroChanges.IsHeard(_record, id) && (_propertyChanged != null || _rare?.Listeners != null)) Tell(property, old, value, BindingPriority.LocalValue);
            return true;
        }

        private void Tell<T>(StyledProperty<T> property, T old, T value, BindingPriority priority)
            => RaiseChanged(property, new AvaloniaPropertyChangedEventArgs<T>(this, property, new Optional<T>(old), new BindingValue<T>(value), priority));

        private bool ClearsShared<T>(StyledProperty<T> property)
        {
            uint id = property.Slot.Id;
            if (!FerroSlots.HasOnlySlots(_address) || !FerroChanges.IsUnwatched(_record, id, out int type) || property.AnswerFor(this, _address, type) is not (>= 0 and var answer) || (answer & 1L << 32) == 0) return false;
            var (old, now) = (GetValue(property), property.GetDefaultValue(this));
            bool isSame = EqualityComparer<T>.Default.Equals(old, now);
            if (!FerroChanges.Clear(_address, _record, id, answer, isSame)) return false;
            if (!isSame && (AvaloniaProperty.IsTold(answer) || FerroChanges.IsHeard(_record, id))) Tell(property, old, now, BindingPriority.Unset);
            return true;
        }

        /// <summary>Whether FerroUI takes a value for the property beside one of .NET now, and does not change it itself meanwhile.</summary>
        private bool TakesSync(AvaloniaProperty property) => _ferroHandle != 0 && !IsSyncSuspended && (property.ReportedBy is null || !property.IsReportedBy(this));

        /// <summary>Whether FerroUI may give the property beside one of .NET its value with that: nothing waits for it, and it does not change it itself.</summary>
        internal bool TakesBeside(AvaloniaProperty property) => property.OwnKind != 0 && TakesSync(property);

        /// <summary>Writes an object and what it is in FerroUI with one call, where nobody in .NET hears the change: false where not.</summary>
        internal unsafe bool WritesBoth<T>(StyledProperty<T> property, T value, FerroObjectForm? form = null)
        {
            if (_record == 0 || !TakesBeside(property) || _propertyChanged != null || _rare?.Listeners != null
                || FerroChanges.IsHeard(_record, property.Slot.Id) || !FerroChanges.IsUnwatched(_record, property.Slot.Id, out int type) || property.IsHeardBesidesItsOwn(this, type)) return false;
            var kept = form ?? property.FormOf(this, value);
            return GivesBeside(property, value, &kept);
        }

        /// <summary>Gives the property of FerroUI beside one of .NET what an object is there, and <paramref name="kept"/> to the one of .NET, unless
        /// that has it: false for what goes another way.</summary>
        private unsafe bool GivesBeside<T>(StyledProperty<T> property, T value, FerroObjectForm* kept)
        {
            var own = new Counterpart { Property = (void*)property.Own, Id = property.FerroPropertyId };
            string? text = null;
            switch ((object?)value)
            {
                case null: own.Kind = property.OwnKind == 1 ? 2 : 0; break;
                case string given when property.OwnKind == 3: (own.Kind, text) = (3, given); break;
                case IBrush brush when property.OwnKind == 1:
                    if (brush is ISolidColorBrush and not AvaloniaObject) (own.Kind, own.Value) = (1, Media.NativeMedia.Paint(brush).Argb);
                    else if (Media.NativeMedia.HandleOf(brush) is not 0 and var handle) (own.Kind, own.Value) = (2, handle);
                    else return false;
                    break;
                default: return false;
            }
            fixed (char* chars = text)
            {
                if (text != null) (own.Value, own.Length) = ((ulong)chars, text.Length);
                FerroNative.Check(FerroSlots.WriteBoth(Address, property.Slot.Address, kept, &own, false));
            }
            GC.KeepAlive(value);
            FerroFreed.Take();
            return true;
        }
        /// <summary>The element that is the value of a property is another one. False where a class does nothing with that by itself.</summary>
        private protected virtual bool ChildChanged(object? before, object? now) => false;
        /// <summary>A child was set, and FerroUI has done with it what it does. It tells the change before.</summary>
        private protected virtual void OnElementWritten() { }

        public void ClearValue(AvaloniaProperty property)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            property.RouteClearValue(this);
        }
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
            if (!StyledProperty<T>.HasObjects && _record != 0 && ClearsShared(property)) return;
            FerroSharedRing.FlushIfPending();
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
            if (StyledProperty<T>.HasObjects) *(FerroObjectForm*)value = property.FormOf(this, coerced);
            else StyledProperty<T>.ToSlot(coerced, property.Slot.Kind, (ulong*)value);
            return true;
        }

        /// <summary>FerroUI gave a property another value, whatever made it do so.</summary>
        internal unsafe void ValueChanged<T>(StyledProperty<T> property, T old, T value, BindingPriority priority, bool isEffective, bool isGiven = false)
        {
            // The classes name each object they react to but inherited ones; a child has an owner to tell in any case.
            bool isPlain = !StyledProperty<T>.HasObjects || isGiven || !property.IsElement && !property.Inherits;
            if (isPlain && _record != 0 && !FerroChanges.IsHeard(_record, property.Slot.Id))
                property.ComesUnheard(this, _address, FerroChanges.ClassOf(_record));
            // FerroUI itself may hear the value, as for a binding between two elements: in .NET nobody does.
            if (isPlain && (isGiven || !StyledProperty<T>.HasObjects || !property.NeedsSync) && isEffective && _record != 0 && _propertyChanged == null && _rare?.Listeners == null
                && property.AnswerFor(this, _address, FerroChanges.ClassOf(_record)) is >= 0 and var answer && !AvaloniaProperty.IsTold(answer)) return;
            if (StyledProperty<T>.HasObjects && EqualityComparer<T>.Default.Equals(old, value)) return;
            if (isEffective && property.NeedsSync && !isGiven) SyncPropertyToFerro(property, old, value);
            if (property.IsElement && isEffective && ChildChanged(old, value) && _propertyChanged == null && _rare?.Listeners == null && _record != 0
                && !FerroChanges.IsHeard(_record, property.Slot.Id) && !property.IsHeardBesidesItsOwn(this, FerroChanges.ClassOf(_record))) return;
            var args = new AvaloniaPropertyChangedEventArgs<T>(this, property, new Optional<T>(old), new BindingValue<T>(value), priority, isEffective);
            if (isEffective) RaiseChanged(property, args);
            else OnPropertyChangedCore(args);
        }

        /// <summary>A value at a priority, or a source of values: what FerroUI has from it goes when it is disposed.</summary>
        private sealed unsafe class ValueSource<T> : IDisposable, IObserver<T>, IObserver<BindingValue<T>>
        {
            private readonly WeakReference<AvaloniaObject> _owner;
            private readonly StyledProperty<T> _property;
            private readonly bool _validates;
            private FerroObjectForm _kept;
            private long _number;
            private IDisposable? _subscription;

            public ValueSource(AvaloniaObject owner, StyledProperty<T> property, BindingPriority priority, T value)
            {
                (_owner, _property) = (new(owner), property);
                ulong* room = stackalloc ulong[4];
                _number = FerroSlots.Set(owner.Address, property.Slot.Address, property.Slot.Kind, ToForm(owner, value, room), (int)priority);
                if (_number == 0) FerroElementBridge.ThrowPending();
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
                *(FerroObjectForm*)room = _property.FormOf(owner, value);
                if (!_property.IsElement) return room;
                // It is no child while a stronger value hides it.
                owner._held.Empty(in _kept);
                _kept = owner.KeepValue(value);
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
                if (status == 1) { if (state == 2 && StyledProperty<T>.HasObjects && !_property.IsElement) owner._held.Empty(*(FerroObjectForm*)room); }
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
                Validated(BindingValueType.UnsetValue, null);
                if (_number != 0 && FerroSlots.Next(_number, 3, null) is not 1 and var status) FerroNative.Check(status);
            }

            public void OnError(Exception error) => OnCompleted();

            public void Dispose()
            {
                if (System.Threading.Interlocked.Exchange(ref _number, 0) is not (not 0 and var number)) return;
                System.Threading.Interlocked.Exchange(ref _subscription, null)?.Dispose();
                Validated(BindingValueType.UnsetValue, null);
                if (_owner.TryGetTarget(out var owner)) owner._held.Empty(in _kept);
                FerroNative.Check(FerroSlots.End(number));
                FerroFreed.Take();
            }
        }

        /// <summary>Whether somebody hears a change of a property: where nobody does, nothing has to be made to tell it.</summary>
        private protected unsafe bool IsHeard(AvaloniaProperty property)
            => _propertyChanged != null || _rare?.Listeners != null || _record == 0 || property.IsHeardByClass(this, _address, FerroChanges.ClassOf(_record));

        protected void RaisePropertyChanged<T>(DirectPropertyBase<T> property, T oldValue, T newValue)
        {
            if (!IsHeard(property)) { property.TellSelectors(_address); ShowWhereFerroPutsIt(property, newValue); return; }
            var args = new AvaloniaPropertyChangedEventArgs<T>(this, property, new Optional<T>(oldValue), new BindingValue<T>(newValue), BindingPriority.LocalValue);
            RaiseChanged(property, args);
        }

        protected bool SetAndRaise<T>(DirectPropertyBase<T> property, ref T field, T value)
        {
            if (EqualityComparer<T>.Default.Equals(field, value)) return false;
            var old = field;
            field = value;
            SetDirectStoreValue(property, value);
            SyncPropertyToFerro(property, old, value);
            RaisePropertyChanged(property, old, value);
            return true;
        }

        private void RaiseChanged(AvaloniaProperty property, AvaloniaPropertyChangedEventArgs args)
        {
            if (property.IsDirect) property.TellSelectors(_address);
            OnPropertyChangedCore(args);
            OnOwnPropertyChanged(args);
            OnPropertyChanged(args);
            property.NotifyChanged(args);
            _propertyChanged?.Invoke(this, args);
            _rare?.Listeners?.Invoke(this, new PropertyChangedEventArgs(property.Name));
            if (property.HoldsElement) ShowWhereFerroPutsIt(property, args.NewValue);
        }

        /// <summary>An element the control did not take as its child is shown where FerroUI puts it.</summary>
        private static void ShowWhereFerroPutsIt<T>(AvaloniaProperty property, T value)
        {
            if (property.HoldsElement && value is Visual { VisualParent: null } element) element.WatchAttachment();
        }

        /// <summary>Whether a virtual member is one an application wrote. The delegate names it, also where the names of members are not kept (Native AOT).</summary>
        private protected static bool IsOfApplication(Delegate member) => !OwnAssemblies.Contains(member.Method.DeclaringType!);

        /// <summary>Whether the class is one of an application that hears the changes of its properties.</summary>
        internal bool HearsInApplication => IsOfApplication((Action<AvaloniaPropertyChangedEventArgs>)OnPropertyChanged) || IsOfApplication((Action<AvaloniaPropertyChangedEventArgs>)OnPropertyChangedCore);

        /// <summary>Whether the class is one of an application that overrides the member that is called for the changes of one property.</summary>
        internal virtual bool OverridesMemberFor(AvaloniaProperty property) => false;

        protected virtual void OnPropertyChangedCore(AvaloniaPropertyChangedEventArgs change) { }

        /// <summary>What a class of this package does with a change where the same class of Avalonia does not override
        /// <see cref="OnPropertyChanged"/>: a subclass compiled against Avalonia calls past such an override.</summary>
        private protected virtual void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change) { }

        /// <summary>FerroUI has a new value already, or gets it in another way.</summary>
        private protected bool IsSyncSuspended;

        /// <summary>Gives FerroUI the default an application has for its class.</summary>
        internal virtual void SendDefault(AvaloniaProperty property, object? value) => SyncPropertyToFerro(property, null, value);

        /// <summary>Gives the property of FerroUI beside one of .NET its value.</summary>
        internal void SyncPropertyToFerro<T>(AvaloniaProperty prop, T old, T value)
        {
            if (prop.FerroPropertyId <= 0 || _ferroHandle == 0 || IsSyncSuspended || !FerroNative.IsAvailable || IsAdopted(prop)) return;
            // One FerroUI changes too gets the value at once, after what waits: the answer is about the value .NET has then.
            if (prop.ReportedBy is null || !prop.IsReportedBy(this)) { Give(prop, old, value); return; }
            FerroSharedRing.FlushIfPending();
            using var writing = typeof(T) == typeof(double) || typeof(T) == typeof(int) ? Writing(prop) : default;
            Give(prop, old, value);
            FerroSharedRing.FlushIfPending();
        }

        private void Give<T>(AvaloniaProperty prop, T old, T value)
        {
            var (handle, id) = (_ferroHandle, prop.FerroPropertyId);
            if (typeof(T) == typeof(double)) FerroNative.SetF64(handle, id, Unsafe.As<T, double>(ref value));
            else if (typeof(T) == typeof(bool)) FerroNative.SetBool(handle, id, Unsafe.As<T, bool>(ref value));
            else if (typeof(T) == typeof(int)) FerroNative.SetI64(handle, id, Unsafe.As<T, int>(ref value));
            else if (Media.MediaParts.Give(this, prop, old, value)) return;
            else
                switch ((object?)value)
                {
                    // Null is a value where the default is another one, as of a check box with three states.
                    case null when Nullable.GetUnderlyingType(prop.PropertyType) is not null && prop.GetDefaultValueUntyped(GetType()) is not null:
                    case null or UnsetValueType when typeof(IBrush).IsAssignableFrom(prop.PropertyType): FerroNative.SetHandle(handle, id, 0); break;
                    case null or UnsetValueType: FerroNative.Clear(handle, id); break;
                    case double number: FerroNative.SetF64(handle, id, number); break;
                    case float number: FerroNative.SetF64(handle, id, number); break;
                    case bool state: FerroNative.SetBool(handle, id, state); break;
                    case int or long: FerroNative.SetI64(handle, id, Convert.ToInt64(value)); break;
                    case Matrix matrix: GiveMatrix(id, matrix); break;
                    case Styling.ThemeVariant variant: AskFor(variant); break;
                    case NumberFormatInfo numbers: FerroSharedRing.FlushIfPending(); FerroCulture.Give(handle, id, numbers); break;
                    case Data.Converters.IValueConverter converter: FerroSharedRing.FlushIfPending(); FerroBindingExpression.Give(this, id, converter); break;
                    case Enum when prop.FerroKind is not (FerroPropKind.Enum or FerroPropKind.Parsed): FerroNative.SetI64(handle, id, Convert.ToInt64(value, CultureInfo.InvariantCulture)); break;
                    case ISolidColorBrush and not AvaloniaObject when prop.PropertyType != typeof(object): FerroNative.SetI64(handle, id, Media.NativeMedia.Paint((IBrush)value!).Argb); break;
                    // A family of a collection of .NET has its name there.
                    case FontFamily { Key: not null } family: FerroNative.SetStr16(handle, id, family.NativeName); break;
                    case { } other when Media.NativeMedia.HandleOf(other) is not 0 and var known: FerroNative.SetHandle(handle, id, known); GC.KeepAlive(other); break;
                    case { } other when TextOf(other, prop.FerroKind is FerroPropKind.String or FerroPropKind.Parsed or FerroPropKind.Enum) is { } text: FerroNative.SetStr16(handle, id, text); break;
                }
        }

        private unsafe void AskFor(Styling.ThemeVariant variant) => FerroElementBridge.Call(() => FerroImports.VariantRequest((void*)_address, variant.Number));

        private unsafe void GiveMatrix(long id, Matrix matrix)
        {
            FerroSharedRing.FlushIfPending();
            FerroNative.Check(FerroImports.SetNumbers(_ferroHandle, id, (double*)&matrix, sizeof(Matrix) / sizeof(double), false));
        }

        /// <summary>The text FerroUI reads a value from, as markup has it; null for one only .NET knows. A number of a property is that of its name,
        /// whose first class may have values of another kind: <paramref name="isRead"/> says that this one is read from a text.</summary>
        internal static string? TextOf(object value, bool isRead = true) => value switch
        {
            string text => text,
            char letter => letter == 0 ? "" : letter.ToString(),
            Animation.IPageTransition transition => Animation.PageTransitions.TextOf(transition),
            TextTrimming or Input.Cursor => value.ToString(),
            // The same in every culture, as FerroUI reads it with its own.
            DateTime or DateTimeOffset => ((IFormattable)value).ToString("o", CultureInfo.InvariantCulture),
            decimal or TimeSpan => ((IFormattable)value).ToString(null, CultureInfo.InvariantCulture),
            IFormattable formattable when isRead => formattable.ToString(null, CultureInfo.InvariantCulture),
            ValueType when isRead => value.ToString(),
            _ => null,
        };

        private bool IsDataValidationEnabled(AvaloniaProperty property)
            => property.GetMetadata(GetType()).EnableDataValidation == true;

        private void NotifyDataValidation(AvaloniaProperty property, BindingValueType state, Exception? error)
        {
            if (IsDataValidationEnabled(property))
                UpdateDataValidation(property, state, error);
        }

        public BindingExpressionBase Bind(AvaloniaProperty property, BindingBase binding)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (binding is null) throw new ArgumentNullException(nameof(binding));
            var expression = binding.CreateExpression(this, property);
            AttachBinding(property, expression);
            (expression as DirectBindingExpression)?.OnAttached();
            (expression as Data.Core.UntypedBindingExpressionBase)?.Thrown?.Throw();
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

        /// <summary>Gives a direct property, or an animated one, a value of any type. A direct one without a value has its default.</summary>
        internal void ApplyUntypedBindingValueInternal(AvaloniaProperty property, object? value, BindingPriority priority)
        {
            if (ReferenceEquals(value, BindingOperations.DoNothing)) return;
            var notification = value as BindingNotification;
            var type = notification?.ErrorType switch { BindingErrorType.Error => BindingValueType.BindingError, BindingErrorType.DataValidationError => BindingValueType.DataValidationError, _ => BindingValueType.Value };
            var error = notification?.Error;
            if (notification is not null) value = notification.HasValue ? notification.Value : AvaloniaProperty.UnsetValue;
            object? converted = null;
            bool hasValue = !ReferenceEquals(value, AvaloniaProperty.UnsetValue) && TryConvert(value, property, out converted);
            if (!hasValue && type == BindingValueType.Value)
                (type, error) = ReferenceEquals(value, AvaloniaProperty.UnsetValue) ? (BindingValueType.UnsetValue, null)
                    : (BindingValueType.BindingError, new InvalidCastException($"Unable to convert '{value ?? "(null)"}' to '{property.PropertyType.Name}'."));
            if (hasValue) property.RouteSetValue(this, property.AllowedUntyped(this, converted), priority);
            else if (type != BindingValueType.DataValidationError)
            {
                if (property.IsDirect) property.RouteSetValue(this, property.GetDefaultValueUntyped(GetType()), priority);
                else if (priority == BindingPriority.LocalValue) property.RouteClearValue(this);
            }
            NotifyDataValidation(property, type, error);
        }

        private void AttachBinding(AvaloniaProperty property, IDisposable sub)
        {
            var bindings = (_rare ??= new()).Bindings ??= new(4);
            if (bindings.TryGetValue(property.Id, out var old)) old.Dispose();
            bindings[property.Id] = sub;
        }

        internal Data.BindingExpressionBase? GetBindingExpressionBaseInternal(AvaloniaProperty property)
        {
            if (_rare?.Bindings is { } bindings && bindings.TryGetValue(property.Id, out var bound) && bound is Data.BindingExpressionBase local) return local;
            // Those of styles are kept here for the store.
            FerroFreed.Take();
            return _held.Last<Data.BindingExpressionBase>(known => ReferenceEquals(known.TargetProperty, property));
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

    public static partial class AvaloniaObjectExtensions
    {

        public static BindingBase ToBinding<T>(this IObservable<T> source)
        {
            if (source is null) throw new ArgumentNullException(nameof(source));
            return new ObservableBinding<T>(source);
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
