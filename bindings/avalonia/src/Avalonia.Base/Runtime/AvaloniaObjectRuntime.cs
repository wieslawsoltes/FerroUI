#nullable enable
global using ValueStore = Avalonia.AvaloniaObject.ValueStore;

namespace Avalonia
{
    /// <summary>An object with properties. FerroUI keeps the values, with their priorities, sources, coercion and inheritance (<c>store.rs</c>);
    /// this class reads them in the memory of FerroUI, writes them there or with one call, and tells the changes FerroUI reports.</summary>
    public unsafe partial class AvaloniaObject : IFerroHolder, Data.Core.IBindingExpressionSink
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

        // ---- The object of FerroUI ---------------------------------------------------------------------------------------

        private ulong _ferroHandle;
        /// <summary>The address of the object in FerroUI, where its values are.</summary>
        private nint _address;
        /// <summary>What both sides know of the object (<see cref="FerroRecord"/>), 0 for one FerroUI made.</summary>
        private nint _record;
        /// <summary>The weak handle FerroUI knows this object by.</summary>
        private GCHandle _weak;
        /// <summary>The objects that are values of this one: FerroUI has their places.</summary>
        private FerroHeld _held;
        private Rare? _rare;
        /// <summary>FerroUI made the element, gives it its look, and may have given it values.</summary>
        private protected bool _isOfFerro;
        [ThreadStatic] private static int t_initCount;

        public AvaloniaObject()
        {
            if (!FerroNative.IsAvailable) return;
            _isOfFerro = FerroObjects.IsTaking && FerroObjects.IsFor(out _ferroHandle);
            var handle = _isOfFerro ? _ferroHandle : CreateNativeFerroHandle();
            if (handle == 0) throw new InvalidOperationException($"FerroUI has no object for {GetType()}.");
            _ferroHandle = handle;
            if (_record == 0)
            {
                _weak = FerroWeak.For(this);
                FerroElements.Add(WeakHandle, handle, 0);
                _address = (nint)FerroImports.ObjectAddress(handle);
            }
            OnNativeObjectCreated(handle);
            OnNativeHandleCreated(handle);
        }

        /// <summary>Makes the object of FerroUI: a type of FerroUI stands for each class of .NET.</summary>
        protected virtual ulong CreateNativeFerroHandle()
        {
            FerroNative.EnsureUiInitialized();
            ref readonly var made = ref FerroClasses.Make(this);
            (_address, _record, _weak) = (made.Object, made.Record, GCHandle.FromIntPtr((nint)((FerroRecord*)made.Record)->Data));
            return made.Handle;
        }

        protected virtual void OnNativeHandleCreated(ulong handle) { }

        /// <summary>As <see cref="OnNativeHandleCreated"/>, for what is no element of the tree.</summary>
        private protected virtual void OnNativeObjectCreated(ulong handle) { }

        /// <summary>The handle of the object in FerroUI, 0 where that is not there.</summary>
        public ulong FerroHandle => _ferroHandle;
        /// <summary>The handle for a property of FerroUI that takes what this object is there; 0 for one FerroUI keeps values for only.</summary>
        internal ulong Counterpart => FerroClasses.Of(GetType()) != FerroClasses.Of(typeof(AvaloniaObject)) ? _ferroHandle : 0;
        private protected GCHandle Weak => _weak;
        internal nint WeakHandle => GCHandle.ToIntPtr(_weak);
        private protected nint NativeRecord => _record;
        /// <summary>The address for a call: without an object of FerroUI there are no values.</summary>
        internal nint NativeAddress => _address != 0 ? _address : throw new InvalidOperationException($"FerroUI is not there, so {GetType()} has no values.");
        private protected nint Address => NativeAddress;
        private void* There => (void*)NativeAddress;

        /// <summary>FerroUI knew what the class overrides when it made the object.</summary>
        private protected bool IsMadeKnown => _record != 0 && ((FerroRecord*)_record)->IsKnown;

        /// <summary>How many times the initialization of the element has begun and not ended: the count is FerroUI's.</summary>
        private protected ref int InitCount => ref _address != 0 ? ref FerroSlots.InitCount(_address) : ref t_initCount;

        public Dispatcher Dispatcher => Dispatcher.UIThread;

        protected internal AvaloniaObject? InheritanceParent
        {
            get => Above(FerroTree.InheritanceParent);
            set { if (_address != 0) FerroNative.Check(FerroImports.StoreInherit((void*)_address, (void*)(value?._address ?? 0))); }
        }

        // ---- What few objects have ---------------------------------------------------------------------------------------

        private sealed class Rare
        {
            /// <summary>The values of direct properties that have no other place, each in a <see cref="StrongBox{T}"/>.</summary>
            public Few<object> Kept;
            /// <summary>The bindings that give properties their local values.</summary>
            public Few<IDisposable> Bindings;
            /// <summary>Who hears one property each. The bindings do.</summary>
            public Few<EventHandler<AvaloniaPropertyChangedEventArgs>> Hearers;
            public PropertyChangedEventHandler? Listeners;
        }

        /// <summary>What an object has for few of its properties, by their numbers, which are not 0.</summary>
        private struct Few<T> where T : class
        {
            private (int Property, T? Value)[]? _all;
            public readonly Span<(int Property, T? Value)> All => _all;

            public readonly T? Of(AvaloniaProperty property)
            {
                foreach (ref readonly var one in All) if (one.Property == property.Id) return one.Value;
                return null;
            }

            public ref T? At(AvaloniaProperty property)
            {
                int at = 0;
                foreach (ref var one in All)
                {
                    if (one.Property == property.Id) return ref one.Value;
                    if (one.Property != 0) at++;
                }
                if (at == All.Length) Array.Resize(ref _all, Math.Max(1, at * 2));
                _all![at].Property = property.Id;
                return ref _all[at].Value;
            }
        }

        /// <summary>One that hears a property of an object which does not keep it.</summary>
        private sealed class WeakHearer(AvaloniaProperty property, IWeakEventSubscriber<AvaloniaPropertyChangedEventArgs> listener)
        {
            private readonly WeakReference<IWeakEventSubscriber<AvaloniaPropertyChangedEventArgs>> _listener = new(listener);
            public bool Is(IWeakEventSubscriber<AvaloniaPropertyChangedEventArgs> other) => _listener.TryGetTarget(out var known) && ReferenceEquals(known, other);

            public void Tell(object? sender, AvaloniaPropertyChangedEventArgs args)
            {
                if (_listener.TryGetTarget(out var known)) known.OnEvent(sender, WeakEvents.AvaloniaPropertyChanged, args);
                else if (((AvaloniaObject)sender!)._rare is { } rare) rare.Hearers.At(property) -= Tell;
            }
        }

        /// <summary>The place of the value of a direct property that has no other one.</summary>
        internal ref T Kept<T>(AvaloniaProperty property, T initial = default!)
        {
            ref var place = ref (_rare ??= new()).Kept.At(property);
            return ref Unsafe.As<StrongBox<T>>(place ??= new StrongBox<T>(initial)).Value!;
        }

        internal bool TryGetDirectStoreValue<T>(AvaloniaProperty property, out T value)
        {
            var place = _rare?.Kept.Of(property);
            value = place is null ? default! : Unsafe.As<StrongBox<T>>(place).Value!;
            return place is not null;
        }

        internal void SetDirectStoreValue<T>(DirectPropertyBase<T> property, T value) => Kept<T>(property) = value;

        // ---- Who hears the changes ---------------------------------------------------------------------------------------

        public event EventHandler<AvaloniaPropertyChangedEventArgs>? PropertyChanged
        {
            add
            {
                if (_propertyChanged == null) OnBoundsRequested();
                HearAll();
                _propertyChanged += value;
            }
            remove
            {
                _propertyChanged -= value;
                if (_rare is { } rare) foreach (ref var one in rare.Hearers.All) one.Value -= value;
            }
        }

        event PropertyChangedEventHandler? INotifyPropertyChanged.PropertyChanged
        {
            add { HearAll(); (_rare ??= new()).Listeners += value; }
            remove { if (_rare is { } rare) rare.Listeners -= value; }
        }

        /// <summary>Somebody asks for the changes of the bounds, or of what is above the element: FerroUI tells them only then.</summary>
        private protected virtual void OnBoundsRequested() { }
        private protected virtual void OnPlacesRequested() { }

        /// <summary>Whether somebody listens to all the properties of this object.</summary>
        private bool HearsAll => _propertyChanged != null || _rare?.Listeners != null;

        private void HearAll()
        {
            Hear(ulong.MaxValue, uint.MaxValue);
            OnPlacesRequested();
        }

        private protected void Hear(AvaloniaProperty property) => Hear(1UL << (int)property.Slot.Id, 1U << (int)(property.Slot.Id >> 6));

        /// <summary>Somebody listens to the properties with these marks: FerroUI tells .NET no others. From any thread.</summary>
        private void Hear(ulong properties, uint high)
        {
            if (_record == 0) return;
            Interlocked.Or(ref ((FerroRecord*)_record)->Heard, properties);
            Interlocked.Or(ref ((FerroRecord*)_record)->HeardHigh, high);
        }

        /// <summary>Somebody hears a property from now on, and with it no other one: a method, or a listener this object does not keep.</summary>
        internal void AddPropertyListener(IWeakEventSubscriber<AvaloniaPropertyChangedEventArgs> listener, AvaloniaProperty property) => AddPropertyListener(new WeakHearer(property, listener).Tell, property);

        internal void AddPropertyListener(EventHandler<AvaloniaPropertyChangedEventArgs> handler, AvaloniaProperty? property)
        {
            if (property is null) return;
            if (property == StyledElement.ParentProperty || property == StyledElement.TemplatedParentProperty || property == Visual.VisualParentProperty || property is { IsDirect: true, Name: "Child" }) OnPlacesRequested();
            if (property.Name == "Bounds") OnBoundsRequested();
            // Who sets a direct property tells its change itself.
            if (!property.IsDirect) Hear(property);
            (_rare ??= new()).Hearers.At(property) += handler;
        }

        internal void RemovePropertyListener(IWeakEventSubscriber<AvaloniaPropertyChangedEventArgs> listener)
        {
            if (_rare is { } rare)
                foreach (ref var one in rare.Hearers.All)
                    foreach (var hearer in Delegate.EnumerateInvocationList(one.Value))
                        if (hearer.Target is WeakHearer weak && weak.Is(listener)) one.Value -= hearer;
        }

        /// <summary>Whether a virtual member is one an application wrote. The delegate names it, also where the names of members are not kept (Native AOT).</summary>
        private protected static bool IsOfApplication(Delegate member) => !OwnAssemblies.Contains(member.Method.DeclaringType!);

        /// <summary>Whether the class is one of an application that hears the changes of its properties.</summary>
        internal bool HearsInApplication => IsOfApplication((Action<AvaloniaPropertyChangedEventArgs>)OnPropertyChanged) || IsOfApplication((Action<AvaloniaPropertyChangedEventArgs>)OnPropertyChangedCore);

        /// <summary>Whether the class is one of an application that overrides the member that is called for the changes of one property.</summary>
        internal virtual bool OverridesMemberFor(AvaloniaProperty property) => false;

        /// <summary>Whether somebody hears a change of a property: where nobody does, nothing has to be made to tell it.</summary>
        private protected bool IsHeard(AvaloniaProperty property) => HearsAll || _rare?.Hearers.Of(property) != null || _record == 0
            || AvaloniaProperty.IsTold(property.AnswerFor(this, ((FerroRecord*)_record)->Class)) || property.IsDirect && property.HasChangedObservers;

        // ---- Values ------------------------------------------------------------------------------------------------------

        ref FerroHeld IFerroHolder.Held => ref _held;

        /// <summary>Keeps an object as long as FerroUI has it.</summary>
        internal FerroObjectForm KeepValue(object? value) => _held.Keep(value, WeakHandle);

        /// <summary>A value in the form it crosses in as one of .NET: an object lies here, or with the one that gave it.</summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal T FromForm<T>(StyledProperty<T> property, void* value)
            => !StyledProperty<T>.HasObjects ? Unsafe.ReadUnaligned<T>(value) : Object(property, (FerroObjectForm*)value);

        private T Object<T>(StyledProperty<T> property, FerroObjectForm* form)
        {
            if (form == null || form->Number == 0) return property.GetDefaultValue(this);
            var held = !property.IsElement ? _held.Read(in *form, WeakHandle) : form->Serial != 0 && GCHandle.FromIntPtr((nint)form->Serial).Target is { } known ? known : At((nint)form->Number);
            return held is Media.ValueInFerro ? Media.ValueInFerro.Read<T>(this, property) : held is T typed ? typed : default!;
        }

        /// <summary>Whether FerroUI has the value itself, which it animates.</summary>
        internal bool IsInFerro(void* form) => form != null && ((FerroObjectForm*)form)->Number != 0 && _held.Read(in *(FerroObjectForm*)form, WeakHandle) is Media.ValueInFerro;

        /// <summary>The values of an object, by the names the original has for them in its store. Those are FerroUI's, whatever gives one; a local value
        /// of a binding goes where both sides have it, and any other binding is a source of FerroUI.</summary>
        internal readonly struct ValueStore(AvaloniaObject owner)
        {
            internal BindingExpressionBase? GetExpression(AvaloniaProperty property) => owner.GetExpression(property);
            public AvaloniaObject Owner => owner;

            public object? GetValue(AvaloniaProperty property) => property.RouteGetValue(owner);

            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            public T GetValue<T>(StyledProperty<T> property)
            {
                ref readonly var slot = ref property.Slot;
                byte* value = FerroSlots.Find(owner._address, slot.Id, out bool elsewhere);
                if (value != null && !StyledProperty<T>.HasObjects && !ValueKind<T>.IsApart) return Unsafe.ReadUnaligned<T>(value);
                if (value != null && StyledProperty<T>.HasObjects && !property.IsElement) return owner.Object(property, *(FerroObjectForm**)value);
                if (value != null || elsewhere) return Read(property);
                if (property.Inherits && *slot.Holders != 0) return FerroSlots.Inherited(owner._address, in slot) is var seen && seen != null ? owner.FromForm(property, seen) : property.GetDefaultValue(owner);
                return StyledProperty<T>.HasObjects && owner._isOfFerro ? property.OfFerro(owner) : property.GetDefaultValue(owner);
            }

            /// <summary>A value FerroUI looks for: one of a style or an animation, one too many for the slots, or one of another form.</summary>
            [MethodImpl(MethodImplOptions.NoInlining)]
            private T Read<T>(StyledProperty<T> property)
            {
                ulong* room = stackalloc ulong[4];
                return FerroImports.SlotRead(owner.There, property.Slot.Address, property.Slot.Kind, room) >= 0 ? owner.FromForm(property, room) : property.GetDefaultValue(owner);
            }

            public Optional<T> GetBaseValue<T>(StyledProperty<T> property)
            {
                ulong* room = stackalloc ulong[4];
                return FerroImports.StoreBase(owner.There, property.Slot.Address, property.Slot.Kind, room) ? owner.FromForm(property, room) : default(Optional<T>);
            }

            /// <summary>The priority of a value and 1, or 255 for none, with 256 for an animated one, 512 for one that is set and 1024 for a current value over it.</summary>
            private int StateOf(AvaloniaProperty property) => property.IsDirect ? 0 : FerroImports.StoreState(owner.There, property.Slot.Address);
            public bool IsAnimating(AvaloniaProperty property) => (StateOf(property) & 256) != 0;
            public bool IsSet(AvaloniaProperty property) => !property.IsDirect && FerroSlots.MayHave(owner.NativeAddress, property.Slot.Id) && (StateOf(property) & 512) != 0;

            public Diagnostics.AvaloniaPropertyValue GetDiagnostic(AvaloniaProperty property)
            {
                int state = StateOf(property);
                return new(property, GetValue(property), (state & 255) == 255 ? BindingPriority.Unset : (BindingPriority)((state & 255) - 1), null, (state & 1024) != 0);
            }

            public IDisposable? SetValue<T>(StyledProperty<T> property, T value, BindingPriority priority)
            {
                if (property.ValidateValue?.Invoke(value) == false) throw new ArgumentException($"{value} is not a valid value for '{property.Name}.");
                if (priority != BindingPriority.LocalValue) return new ValueSource<T>(owner, property, priority, value);
                owner.Write(property, value);
                return null;
            }

            public void SetCurrentValue<T>(StyledProperty<T> property, T value) => owner.WriteInFerro(property, value, isCurrent: true);

            public void SetLocalValue<T>(StyledProperty<T> property, T value)
            {
                if (value is UnsetValueType) ClearValue(property);
                else if (value is not DoNothingType) owner.Write(property, value);
            }

            public void ClearValue(AvaloniaProperty property)
            {
                if (property.IsDirect) return;
                FerroSharedRing.FlushIfPending();
                FerroNative.Check(FerroImports.SlotClear(owner.There, property.Slot.Address));
                FerroFreed.Take();
            }

            public void CoerceValue(AvaloniaProperty property)
            {
                if (!property.IsDirect) FerroNative.Check(FerroImports.StoreCoerce(owner.There, property.Slot.Address));
            }

            public IDisposable AddBinding<T>(StyledProperty<T> property, IObservable<T> source, BindingPriority priority)
                => Follow(property, source, priority, static (to, owner, value) => to.Set(owner, value));

            public IDisposable AddBinding<T>(StyledProperty<T> property, IObservable<BindingValue<T>> source, BindingPriority priority)
                => Follow(property, source, priority, static (to, owner, value) => to.Set(owner, value));

            public IDisposable AddBinding<T>(StyledProperty<T> property, IObservable<object?> source, BindingPriority priority)
                => Follow(property, source, priority, static (to, owner, value) => to.Set(owner, BindingValue<T>.FromUntyped(value, to.Property.PropertyType)));

            public IDisposable AddBinding<T>(DirectPropertyBase<T> property, IObservable<T> source)
                => Follow(property, source, BindingPriority.LocalValue, static (to, owner, value) => owner.SetDirectValueUnchecked((DirectPropertyBase<T>)to.Property, value));

            public IDisposable AddBinding<T>(DirectPropertyBase<T> property, IObservable<BindingValue<T>> source)
                => Follow(property, source, BindingPriority.LocalValue, static (to, owner, value) => owner.SetDirectValueUnchecked((DirectPropertyBase<T>)to.Property, value));

            public IDisposable AddBinding<T>(DirectPropertyBase<T> property, IObservable<object?> source)
                => Follow(property, source, BindingPriority.LocalValue, static (to, owner, value) => owner.SetDirectValueUnchecked((DirectPropertyBase<T>)to.Property, BindingValue<T>.FromUntyped(value)));

            private IDisposable Follow<T, TFrom>(AvaloniaProperty<T> property, IObservable<TFrom> source, BindingPriority priority, Action<ValueObserver<T, TFrom>, AvaloniaObject, TFrom> take)
            {
                if (priority == BindingPriority.LocalValue) return owner.Attach(property, new ValueObserver<T, TFrom>(owner, property, null, take), source, static (to, from) => to.Start(from));
                var observer = new ValueObserver<T, TFrom>(owner, property, new ValueSource<T>(owner, (StyledProperty<T>)property, priority), take);
                observer.Start(source);
                return observer;
            }

            /// <summary>The binding of a local value has no more values.</summary>
            public void OnLocalValueBindingCompleted(AvaloniaProperty property, IDisposable binding)
            {
                if (owner._rare is not { } rare || !ReferenceEquals(rare.Bindings.Of(property), binding)) return;
                rare.Bindings.At(property) = null;
                ClearValue(property);
            }
        }

        private ValueStore _values => new(this);

        /// <summary>Gives a property its local value: where both sides have it, unless FerroUI has to hear of it at once.</summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        private void Write<T>(StyledProperty<T> property, T value)
        {
            var record = (FerroRecord*)_record;
            uint id = property.Slot.Id;
            if (record != null && !record->IsWatched(id) && property.AnswerFor(this, record->Class) is >= 0 and var answer
                && (StyledProperty<T>.HasObjects || AvaloniaProperty.IsTold(answer) || record->IsHeard(id) ? WritesAndTells(property, value, answer) : WritesNumber(property, value, answer))) return;
            WriteInFerro(property, value, isCurrent: false);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        private bool WritesNumber<T>(StyledProperty<T> property, T value, long answer)
        {
            ulong* room = stackalloc ulong[4];
            StyledProperty<T>.ToSlot(value, room);
            // A number that is no member of an enumeration of FerroUI, which the answer has the count of, is refused there.
            if (typeof(T).IsEnum && property.Slot.Kind == 1 && *room >= (ulong)answer >> 40) return false;
            return FerroSlots.Write(_address, (FerroRecord*)_record, property.Slot.Id, answer, room, StyledProperty<T>.SlotSize);
        }

        /// <summary>As <see cref="WritesNumber"/>, for an object, which takes the place of the one before, and for a change somebody in .NET hears, who is told here.</summary>
        private bool WritesAndTells<T>(StyledProperty<T> property, T value, long answer)
        {
            uint id = property.Slot.Id;
            FerroObjectForm* place = null;
            if (StyledProperty<T>.HasObjects && (value is null || property.IsElement || (place = FerroSlots.FindPlace(_address, id)) == null || property.NeedsSync && !TakesSync(property))) return false;
            var old = _values.GetValue(property);
            bool isSame = EqualityComparer<T>.Default.Equals(old, value);
            if (place == null) { if (!WritesNumber(property, value, answer)) return false; }
            else if (!isSame)
            {
                if (!_held.Replace(place, value!, WeakHandle)) return false;
                FerroSlots.Changed(_address, (FerroRecord*)_record, answer);
            }
            if (isSame) return true;
            if (property.NeedsSync) SyncPropertyToFerro(property, old, value);
            if (AvaloniaProperty.IsTold(answer) || HearsAll) RaisePropertyChanged(property, old, value, BindingPriority.LocalValue, true);
            else TellHearers(property, old, value, BindingPriority.LocalValue);
            return true;
        }

        /// <summary>Gives FerroUI a value of this object. It tells the change before this returns (<see cref="ValueChanged{T}"/>).</summary>
        private void WriteInFerro<T>(StyledProperty<T> property, T value, bool isCurrent)
        {
            ref readonly var slot = ref property.Slot;
            ulong* room = stackalloc ulong[4];
            property.ToForm(this, value, room);
            var record = (FerroRecord*)_record;
            // Where nobody in .NET hears the change, one call gives both properties their value.
            bool isBoth = StyledProperty<T>.HasObjects && property.OwnKind != 0 && !isCurrent && record != null && TakesSync(property) && !HearsAll && !record->IsHeard(slot.Id) && !record->IsWatched(slot.Id)
                && !AvaloniaProperty.IsTold(property.AnswerFor(this, record->Class)) && (property.OwnKind < 8 || !EqualityComparer<T>.Default.Equals(GetValue(property), value)) && GivesBeside(property, value, (FerroObjectForm*)room);
            if (!isBoth) FerroNative.Check(FerroImports.SlotWrite(There, slot.Address, slot.Kind, room, isCurrent));
            if (!StyledProperty<T>.HasObjects) return;
            GC.KeepAlive(value);
            FerroFreed.Take();
            if (property.IsElement) OnElementWritten();
        }

        /// <summary>FerroUI gave a property another value, whatever made it do so.</summary>
        internal void ValueChanged<T>(StyledProperty<T> property, T old, T value, BindingPriority priority, bool isEffective, bool isGiven)
        {
            var record = (FerroRecord*)_record;
            // FerroUI tells objects apart, .NET what they are: an equal one is no change.
            if (StyledProperty<T>.HasObjects && EqualityComparer<T>.Default.Equals(old, value)) return;
            // An object no class names is told in any case, unless FerroUI has it from its own property: a child has an owner to tell.
            if (record != null && (!StyledProperty<T>.HasObjects || isGiven || !property.IsElement && !property.Inherits))
            {
                var answer = property.AnswerFor(this, record->Class);
                // FerroUI itself may hear the value, as for a binding between two elements: in .NET nobody does.
                if (!AvaloniaProperty.IsTold(answer) && (isGiven || !StyledProperty<T>.HasObjects || !property.NeedsSync) && isEffective && !HearsAll)
                {
                    TellHearers(property, old, value, priority);
                    return;
                }
            }
            if (isEffective && property.NeedsSync && !isGiven) SyncPropertyToFerro(property, old, value);
            if (property.IsElement && isEffective)
            {
                ElementValueChanged(old, value);
                if (!IsHeard(property)) return;
            }
            RaisePropertyChanged(property, old, value, priority, isEffective);
        }

        /// <summary>The element that is the value of a property is another one: FerroUI has it in its trees, and here somebody has its object.</summary>
        private protected virtual void ElementValueChanged(object? before, object? now) { }
        /// <summary>A child was set, and FerroUI has done with it what it does. It tells the change before.</summary>
        private protected virtual void OnElementWritten() { }

        /// <summary>A property changed that no class hears: an event of its own tells it.</summary>
        private protected virtual void OnChangedForHearers(AvaloniaProperty property) { }

        /// <summary>Tells a change to those who hear only this property, which keep nothing of what they are told.</summary>
        private void TellHearers<T>(StyledProperty<T> property, T old, T value, BindingPriority priority)
        {
            OnChangedForHearers(property);
            if (_rare?.Hearers.Of(property) is not { } hearers) return;
            var args = property.TakeArgs() ?? new(this, property, default, default, priority);
            args.SetSender(this);
            (args.OldValue, args.NewValue, args.Priority) = (old, value, priority);
            hearers(this, args);
            (args.OldValue, args.NewValue) = (default, default);
            property.GiveArgs(args);
        }

        protected void RaisePropertyChanged<T>(DirectPropertyBase<T> property, T oldValue, T newValue)
        {
            property.TellSelectors(_address);
            if (IsHeard(property)) RaisePropertyChanged(property, oldValue, newValue, BindingPriority.LocalValue, true);
        }

        protected bool SetAndRaise<T>(DirectPropertyBase<T> property, ref T field, T value)
        {
            if (EqualityComparer<T>.Default.Equals(field, value)) return false;
            var old = field;
            field = value;
            SyncPropertyToFerro(property, old, value);
            RaisePropertyChanged(property, old, value);
            return true;
        }

        /// <summary>What a class of this package does with a change where the same class of Avalonia does not override
        /// <see cref="OnPropertyChanged"/>: a subclass compiled against Avalonia calls past such an override.</summary>
        private protected virtual void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change) { }

        // ---- The property of FerroUI beside one of .NET ------------------------------------------------------------------

        /// <summary>Whether FerroUI takes a value for the property beside one of .NET now, and does not change it itself meanwhile.</summary>
        private bool TakesSync(AvaloniaProperty property) => property.ReportedBy is null || !property.IsReportedBy(this);

        /// <summary>Gives FerroUI the default an application has for its class.</summary>
        internal virtual void SendDefault(AvaloniaProperty property, object? value) => SyncPropertyToFerro(property, null, value);

        /// <summary>Gives the property of FerroUI beside one of .NET its value.</summary>
        internal void SyncPropertyToFerro<T>(AvaloniaProperty property, T old, T value)
        {
            if (property.FerroPropertyId <= 0 || _ferroHandle == 0 || IsAdopted(property)) return;
            if (TakesSync(property)) { Give(property, old, value); return; }
            // One FerroUI changes too gets the value at once, after what waits: the answer is about the value .NET has then.
            FerroSharedRing.FlushIfPending();
            if (typeof(T) != typeof(double) && typeof(T) != typeof(int)) Give(property, old, value);
            else using (Writing(property)) Give(property, old, value);
            FerroSharedRing.FlushIfPending();
        }

        private void Give<T>(AvaloniaProperty property, T old, T value)
        {
            if (property.OwnKind != 0 && GivesBeside(property, value, null) || !typeof(T).IsPrimitive && Media.MediaParts.Give(this, property, old, value)) return;
            switch ((object?)value)
            {
                case Styling.ThemeVariant variant: FerroCalls.VariantRequest(There, variant.Number); break;
                case NumberFormatInfo numbers: FerroSharedRing.FlushIfPending(); FerroCulture.Give(_ferroHandle, property.FerroPropertyId, numbers); break;
                case Data.Converters.IValueConverter converter: FerroSharedRing.FlushIfPending(); Data.NativeBindings.Give(this, property.FerroPropertyId, converter); break;
                default: GivesBeside(property, value, null); break;
            }
        }

        /// <summary>Gives the property of FerroUI beside one of .NET what a value is there, and <paramref name="kept"/> to the one of .NET, unless
        /// that has it: false for what FerroUI knows nothing of.</summary>
        private bool GivesBeside<T>(AvaloniaProperty property, T value, FerroObjectForm* kept)
        {
            var (kind, bits, text) = Beside(property, value);
            if (kind < 0) return false;
            // No template is not the template of a theme.
            if (kind == 0 && property.OwnKind == 9 && (kept != null || IsSet(property))) kind = 9;
            FerroObjectForm form;
            // The default of its class is no value of the object.
            if (kind == 8 && kept == null && !IsSet(property)) { form = KeepValue(value); bits = (ulong)&form; }
            var matrix = kind == 7 ? (Matrix)(object)value! : default;
            fixed (char* chars = text)
            {
                var own = new Counterpart { Property = property.Own, Id = property.FerroPropertyId, Kind = kind, Value = text != null ? (ulong)chars : kind == 7 ? (ulong)&matrix : bits, Length = text?.Length ?? sizeof(Matrix) / sizeof(double) };
                FerroNative.Check(FerroImports.SlotWriteBoth(There, kept != null || kind == 8 ? property.Slot.Address : null, kept, &own));
            }
            GC.KeepAlive(value);
            FerroFreed.Take();
            return true;
        }

        /// <summary>What a value of .NET is in FerroUI (<c>Counterpart</c> in <c>slots.rs</c>): the kind with its bits or its text, or -1.</summary>
        private (int Kind, ulong Bits, string? Text) Beside<T>(AvaloniaProperty property, T value)
        {
            if (typeof(T) == typeof(double)) return (4, Unsafe.As<T, ulong>(ref value), null);
            if (typeof(T) == typeof(bool)) return (5, Unsafe.As<T, byte>(ref value), null);
            if (typeof(T) == typeof(int)) return (6, (ulong)Unsafe.As<T, int>(ref value), null);
            if (property.OwnKind is 3 or 8 && value is string given) return (3, 0, given);
            if (property.OwnKind >= 8 && (object?)value is { } own and not UnsetValueType)
                return property.OwnKind == 9 ? (9, (ulong)FerroElementBridge.TemplateId(own), null) : own is StyledElement { FerroHandle: not 0 and var element } ? (2, element, null) : (8, 0, null);
            bool isRead = property.FerroKind is FerroPropKind.String or FerroPropKind.Parsed or FerroPropKind.Enum;
            return (object?)value switch
            {
                // Null is a value where the default is another one, as of a check box with three states.
                null when property.OwnKind == 1 || Nullable.GetUnderlyingType(property.PropertyType) is not null && property.GetDefaultValueUntyped(GetType()) is not null => (2, 0, null),
                null or UnsetValueType => (typeof(IBrush).IsAssignableFrom(property.PropertyType) ? 2 : 0, 0, null),
                ISolidColorBrush brush and not AvaloniaObject when property.PropertyType != typeof(object) => (1, Media.NativeMedia.Paint(brush).Argb, null),
                bool state => (5, state ? 1UL : 0, null),
                double or float => (4, BitConverter.DoubleToUInt64Bits(Convert.ToDouble(value, CultureInfo.InvariantCulture)), null),
                int or long => (6, (ulong)Convert.ToInt64(value, CultureInfo.InvariantCulture), null),
                Enum when property.FerroKind is not (FerroPropKind.Enum or FerroPropKind.Parsed) => (6, (ulong)Convert.ToInt64(value, CultureInfo.InvariantCulture), null),
                Matrix => (7, 0, null),
                { } other when Media.NativeMedia.HandleOf(other) is not 0 and var known => (2, known, null),
                { } other when TextOf(other, isRead) is { } text => (3, 0, text),
                _ => (-1, 0, null),
            };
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

        // ---- Bindings ----------------------------------------------------------------------------------------------------

        internal BindingExpressionBase Bind(AvaloniaProperty property, BindingBase binding, object? anchor)
        {
            VerifyAccess();
            var expression = !property.IsDirect && binding is IFollowedBinding followed && followed.IsFollowed(property) ? new FollowedExpression(followed) : binding.CreateInstance(this, property, anchor);
            if (expression.DefaultPriority == BindingPriority.LocalValue || property.IsDirect)
                return Attach(property, expression, (Target: this, property), static (expression, to) =>
                {
                    expression.Attach(to.Target, null, to.Target, to.property, BindingPriority.LocalValue);
                    expression.Start(produceValue: true);
                });
            if (expression is FollowedExpression)
            {
                expression.Attach(this, null, this, property, expression.DefaultPriority);
                expression.Start(produceValue: true);
            }
            else property.Follow(this, expression, expression.DefaultPriority, 0);
            return expression;
        }

        /// <summary>Starts the binding that gives a property its local value, in place of the one before.</summary>
        private TBinding Attach<TBinding, TSource>(AvaloniaProperty property, TBinding binding, TSource source, Action<TBinding, TSource> start) where TBinding : class, IDisposable
        {
            var rare = _rare ??= new();
            rare.Bindings.Of(property)?.Dispose();
            rare.Bindings.At(property) = binding;
            start(binding, source);
            return binding;
        }

        void Data.Core.IBindingExpressionSink.OnChanged(BindingExpressionBase instance, bool hasValueChanged, bool hasErrorChanged)
        {
            var property = instance.TargetProperty!;
            if (hasValueChanged) property.RouteSetDirectValueUnchecked(this, instance);
            if (hasErrorChanged && ((PropertyStore.IValueEntry)instance).GetDataValidationState(out var type, out var error)) UpdateDataValidation(property, type, error);
        }

        void Data.Core.IBindingExpressionSink.OnCompleted(BindingExpressionBase instance)
        {
            if (instance.IsDataValidationEnabled) UpdateDataValidation(instance.TargetProperty!, BindingValueType.UnsetValue, null);
            _values.OnLocalValueBindingCompleted(instance.TargetProperty!, instance);
        }

        internal BindingExpressionBase? GetExpression(AvaloniaProperty property)
        {
            if (_rare?.Bindings.Of(property) is { } bound) return bound as BindingExpressionBase;
            // Those of other priorities are kept here for the store.
            FerroFreed.Take();
            return _held.Last<BindingExpressionBase>(known => ReferenceEquals(known.TargetProperty, property));
        }

        /// <summary>Has a property follow a binding at a priority, by the <paramref name="number"/> FerroUI has for its values where it asked: the form is that of the expression,
        /// which this object keeps as long as the store has the source.</summary>
        internal FerroObjectForm Follow<T>(StyledProperty<T> property, BindingExpressionBase expression, BindingPriority priority, long number)
        {
            var source = new ValueSource<T>(this, property, priority, number) { Expression = KeepValue(expression) };
            expression.Attach(source, null, this, property, priority);
            expression.Start(produceValue: true);
            return source.Expression;
        }

        /// <summary>A value at a priority, or a source of values for what follows an observable or a binding: what FerroUI has from it goes when it is disposed.</summary>
        private sealed class ValueSource<T> : IDisposable, Data.Core.IBindingExpressionSink
        {
            private readonly WeakObject _owner;
            private readonly StyledProperty<T> _property;
            private readonly bool _validates;
            private FerroObjectForm _kept;
            private long _number;
            public FerroObjectForm Expression;

            public ValueSource(AvaloniaObject owner, StyledProperty<T> property, BindingPriority priority, T value)
            {
                (_owner, _property) = (new(owner), property);
                ulong* room = stackalloc ulong[4];
                ToForm(owner, value, room);
                _number = FerroImports.StoreSet(owner.There, property.Slot.Address, property.Slot.Kind, room, (int)priority);
                if (_number == 0) FerroElementBridge.ThrowPending();
            }

            /// <summary>What takes the values, by the <paramref name="number"/> FerroUI has for them where it asked.</summary>
            public ValueSource(AvaloniaObject owner, StyledProperty<T> property, BindingPriority priority, long number = 0)
            {
                (_owner, _property) = (new(owner), property);
                _validates = property.GetMetadata(owner).EnableDataValidation == true;
                _number = number != 0 ? number : FerroImports.StoreOpen(owner.There, property.Slot.Address, property.Slot.Kind, (int)priority);
            }

            private void ToForm(AvaloniaObject owner, T value, ulong* room)
            {
                _property.ToForm(owner, value, room);
                if (!_property.IsElement) return;
                // It is no child while a stronger value hides it.
                owner._held.Empty(in _kept);
                _kept = owner.KeepValue(value);
            }

            void Data.Core.IBindingExpressionSink.OnCompleted(BindingExpressionBase instance) => Dispose();

            void Data.Core.IBindingExpressionSink.OnChanged(BindingExpressionBase instance, bool hasValueChanged, bool hasErrorChanged)
            {
                if (_number == 0) return;
                // The object the binding is for may be gone before what it follows.
                if (!_owner.TryGetTarget(out var owner)) { instance.Dispose(); return; }
                if (hasValueChanged) Give(owner, PropertyStore.IValueEntry.TryGetValue<T>(instance, out var value), value);
                if (hasErrorChanged && _validates && ((PropertyStore.IValueEntry)instance).GetDataValidationState(out var type, out var error)) owner.UpdateDataValidation(_property, type, error);
            }

            /// <summary>Gives FerroUI the value there is now, or that there is none: false where the source has ended.</summary>
            public bool Give(AvaloniaObject owner, bool hasValue, T value)
            {
                if (_number == 0) return false;
                ulong* room = stackalloc ulong[4];
                if (hasValue) ToForm(owner, _property.Allowed(owner, value), room);
                int status = FerroImports.StoreNext(_number, hasValue ? 2 : 0, room);
                if (status != 1) FerroNative.Check(status);
                // The source ended meanwhile, and nobody has the object.
                else if (hasValue && StyledProperty<T>.HasObjects && !_property.IsElement) owner._held.Empty(*(FerroObjectForm*)room);
                FerroFreed.Take();
                return true;
            }

            public void Dispose()
            {
                if (Interlocked.Exchange(ref _number, 0) is not (not 0 and var number)) return;
                if (_owner.TryGetTarget(out var owner))
                {
                    if (_validates) owner.UpdateDataValidation(_property, BindingValueType.UnsetValue, null);
                    owner._held.Empty(in _kept);
                    owner._held.Empty(in Expression);
                }
                FerroNative.Check(FerroImports.StoreEnd(number));
                FerroFreed.Take();
            }
        }

        /// <summary>Has a property follow a source of the application, whose values are its local value or, with <paramref name="to"/>, come at another priority.
        /// They are taken on the UI thread.</summary>
        private sealed class ValueObserver<T, TFrom>(AvaloniaObject owner, AvaloniaProperty<T> property, ValueSource<T>? to, Action<ValueObserver<T, TFrom>, AvaloniaObject, TFrom> take) : IObserver<TFrom>, IDisposable
        {
            private readonly WeakObject _owner = new(owner);
            private readonly bool _validates = property.GetMetadata(owner).EnableDataValidation == true;
            private Optional<T> _last;
            private IDisposable? _subscription;

            public AvaloniaProperty<T> Property => property;
            public void Start(IObservable<TFrom> source) => _subscription = source.Subscribe(this);

            public void OnNext(TFrom value)
            {
                if (!Dispatcher.UIThread.CheckAccess()) Post(value);
                else if (_owner.TryGetTarget(out var owner)) take(this, owner, value);
                // The object may be gone before what it follows.
                else Dispose();
            }

            private void Post(TFrom value) => Dispatcher.UIThread.Post(() => OnNext(value));

            /// <summary>Gives a styled property a value: its default where there is none, or one it does not take.</summary>
            public void Set(AvaloniaObject owner, BindingValue<T> value)
            {
                if (value.Type == BindingValueType.DoNothing) return;
                var (styled, type) = ((StyledProperty<T>)property, value.Type);
                bool isRefused = value.HasValue && styled.ValidateValue?.Invoke(value.Value) == false;
                if (isRefused && to != null) value = BindingValue<T>.BindingError(new InvalidCastException($"'{value.Value}' is not a valid value."));
                if (isRefused || !value.HasValue && type != BindingValueType.DataValidationError) value = value.WithValue(styled.GetDefaultValue(owner));
                if (to is null)
                {
                    if (value.HasValue) owner._values.SetLocalValue(styled, value.Value);
                }
                else
                {
                    if (!value.HasValue || _last.Equals(value.ToOptional())) return;
                    _last = value.ToOptional();
                    if (!to.Give(owner, true, value.Value)) return;
                    type = value.Type;
                }
                if (_validates) owner.UpdateDataValidation(property, type, value.Error);
            }

            public void OnError(Exception error) => OnCompleted();

            public void OnCompleted()
            {
                to?.Dispose();
                if (to != null || !_owner.TryGetTarget(out var owner)) return;
                if (_validates) owner.UpdateDataValidation(property, BindingValueType.UnsetValue, null);
                owner._values.OnLocalValueBindingCompleted(property, this);
            }

            public void Dispose()
            {
                Interlocked.Exchange(ref _subscription, null)?.Dispose();
                OnCompleted();
            }
        }
    }

    /// <summary>An object somebody does not keep: the weak handle FerroUI knows it by. That stands for another object once this one is gone, whose handle in
    /// FerroUI is another one.</summary>
    internal readonly struct WeakObject(AvaloniaObject target)
    {
        private readonly nint _weak = target.WeakHandle;
        private readonly ulong _handle = target.FerroHandle;

        public bool TryGetTarget([System.Diagnostics.CodeAnalysis.NotNullWhen(true)] out AvaloniaObject? target)
        {
            target = _weak != 0 && GCHandle.FromIntPtr(_weak).Target is AvaloniaObject found && found.FerroHandle == _handle ? found : null;
            return target is not null;
        }

        private static readonly WeakReference<object?> s_none = new(null);
        private static WeakReference<object?> s_last = s_none, s_before = s_none;

        /// <summary>A weak reference to what a binding follows. The bindings of a view follow its element and its data one after the other, so the last
        /// two serve the next ones too: each has a handle and a finalizer. Nobody gives one another target.</summary>
        public static WeakReference<object?> To(object? target)
        {
            var (last, before) = (s_last, s_before);
            if (target is null) return s_none;
            if (last.TryGetTarget(out var known) && ReferenceEquals(known, target)) return last;
            if (!before.TryGetTarget(out known) || !ReferenceEquals(known, target)) before = new(target);
            (s_last, s_before) = (before, last);
            return before;
        }
    }
}
