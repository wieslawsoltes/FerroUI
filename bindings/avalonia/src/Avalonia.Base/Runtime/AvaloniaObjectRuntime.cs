#nullable enable
using Avalonia.PropertyStore;

namespace Avalonia
{
    /// <summary>An object with properties. FerroUI keeps the values, with their priorities, sources, coercion and inheritance (<c>store.rs</c>);
    /// this class reads them in the memory of FerroUI, writes them there or with one call, and tells the changes FerroUI reports.</summary>
    public unsafe partial class AvaloniaObject : IFerroHolder, Data.Core.IBindingExpressionSink
    {
        static AvaloniaObject() => FerroClasses.IsOwn = OwnAssemblies.Contains;

        // ---- The object of FerroUI ---------------------------------------------------------------------------------------

        private ulong _ferroHandle;
        /// <summary>The address of the object in FerroUI, where its values are.</summary>
        internal nint _address;
        /// <summary>What both sides know of the object (<see cref="FerroRecord"/>), 0 for one FerroUI made.</summary>
        private nint _record;
        /// <summary>The weak handle FerroUI knows this object by.</summary>
        private GCHandle _weak;
        /// <summary>The objects that are values of this one: FerroUI has their places.</summary>
        private FerroHeld _held;
        internal Rare? _rare;
        /// <summary>FerroUI made the element, gives it its look, and may have given it values.</summary>
        internal bool _isOfFerro;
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
                FerroElements.Add(WeakHandle, handle);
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
            (_address, _record, _weak) = ((nint)made.Object, (nint)made.Record, GCHandle.FromIntPtr((nint)made.Record->Data));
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
        internal nint NativeAddress { [MethodImpl(MethodImplOptions.AggressiveInlining)] get => _address != 0 ? _address : NotThere(); }
        private nint NotThere() => throw new InvalidOperationException($"FerroUI is not there, so {GetType()} has no values.");
        private protected nint Address => NativeAddress;
        internal void* There => (void*)NativeAddress;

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

        internal sealed class Rare
        {
            /// <summary>The values of direct properties that have no other place, each in a <see cref="StrongBox{T}"/>.</summary>
            public Few<object> Kept;
            /// <summary>The bindings that give properties their local values.</summary>
            public Few<BindingExpressionBase> Bindings;
            /// <summary>Who hears one property each. The bindings do.</summary>
            public Few<EventHandler<AvaloniaPropertyChangedEventArgs>> Hearers;
            public PropertyChangedEventHandler? Listeners;
        }

        /// <summary>What an object has for few of its properties, by their numbers, which are not 0.</summary>
        internal struct Few<T> where T : class
        {
            private (int Property, T? Value)[]? _all;
            public readonly Span<(int Property, T? Value)> All => _all;

            public readonly T? Of(int property)
            {
                foreach (ref readonly var one in All) if (one.Property == property) return one.Value;
                return null;
            }

            public ref T? At(int property)
            {
                int at = 0;
                while (at < All.Length && All[at].Property != property && All[at].Property != 0) at++;
                if (at == All.Length) Array.Resize(ref _all, Math.Max(1, at * 2));
                _all![at].Property = property;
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
                else if (((AvaloniaObject)sender!)._rare is { } rare) rare.Hearers.At(property.Id) -= Tell;
            }
        }

        /// <summary>The place of the value of a direct property that has no other one.</summary>
        internal ref T Kept<T>(AvaloniaProperty property, T initial = default!)
        {
            ref var place = ref (_rare ??= new()).Kept.At(property.Id);
            return ref Unsafe.As<StrongBox<T>>(place ??= new StrongBox<T>(initial)).Value!;
        }

        internal bool TryGetDirectStoreValue<T>(AvaloniaProperty property, out T value)
        {
            var place = _rare?.Kept.Of(property.Id);
            value = place is null ? default! : Unsafe.As<StrongBox<T>>(place).Value!;
            return place is not null;
        }

        // ---- Who hears the changes ---------------------------------------------------------------------------------------

        /// <summary>Has FerroUI find this object for its element, and call it for these too: it tells the changes of the bounds, of what is above
        /// the element and what happens in the trees only then.</summary>
        private protected virtual void RequestHooks(FerroHooks hooks) { }

        /// <summary>Whether somebody listens to all the properties of this object.</summary>
        private bool HearsAll => _propertyChanged != null || _rare?.Listeners != null;

        private void HearAll()
        {
            if (HearsAll) return;
            Hear(ulong.MaxValue, uint.MaxValue);
            foreach (var property in AvaloniaPropertyRegistry.Instance.GetRegisteredDirect(GetType())) _ = property.IsThere;
            RequestHooks(FerroHooks.Bounds | FerroHooks.Places);
        }

        private void LetGo(EventHandler<AvaloniaPropertyChangedEventArgs>? handler)
        {
            if (_rare is { } rare) foreach (ref var one in rare.Hearers.All) one.Value -= handler;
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
            if (property == StyledElement.ParentProperty || property == StyledElement.TemplatedParentProperty || property == Visual.VisualParentProperty || property is { IsDirect: true, Name: "Child" }) RequestHooks(FerroHooks.Places);
            if (property.Name == "Bounds") RequestHooks(FerroHooks.Bounds);
            // Who sets a direct property tells its change itself, unless FerroUI has the value.
            if (!property.IsDirect || property.IsThere) Hear(property);
            (_rare ??= new()).Hearers.At(property.Id) += handler;
        }

        internal void RemovePropertyListener(IWeakEventSubscriber<AvaloniaPropertyChangedEventArgs> listener)
        {
            if (_rare is { } rare)
                foreach (ref var one in rare.Hearers.All)
                    foreach (var hearer in Delegate.EnumerateInvocationList(one.Value))
                        if (hearer.Target is WeakHearer weak && weak.Is(listener)) one.Value -= hearer;
        }

        /// <summary>Whether a virtual member is one an application wrote. The delegate names it, also where the names of members are not kept (Native AOT).</summary>
        internal static bool IsOfApplication(Delegate member) => !OwnAssemblies.Contains(member.Method.DeclaringType!);

        /// <summary>The same for a property, which no delegate names: one whose name is not kept counts as written by the application.</summary>
        private protected bool IsOfApplication(string property)
            => !OwnAssemblies.Contains(GetType()) && !(GetType().GetProperty(property, System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic)?.DeclaringType is { } type && OwnAssemblies.Contains(type));

        /// <summary>Whether the class is one of an application that hears the changes of its properties.</summary>
        internal bool HearsInApplication => IsOfApplication((Action<AvaloniaPropertyChangedEventArgs>)OnPropertyChanged) || IsOfApplication((Action<AvaloniaPropertyChangedEventArgs>)OnPropertyChangedCore);

        /// <summary>Whether the class is one of an application that overrides the member that is called for the changes of one property.</summary>
        internal virtual bool OverridesMemberFor(AvaloniaProperty property) => false;

        /// <summary>Whether somebody hears a change of a property: where nobody does, nothing has to be made to tell it.</summary>
        internal bool IsHeard(AvaloniaProperty property) => HearsAll || _rare?.Hearers.Of(property.Id) != null || _record == 0
            || AvaloniaProperty.IsTold(property.AnswerFor(this, ((FerroRecord*)_record)->Class)) || property.IsDirect && property.HasChangedObservers;

        /// <summary>The same for a styled property the class itself hears: whether anybody else does, in .NET or in FerroUI.</summary>
        private protected bool IsHeardByOthers(AvaloniaProperty property) => HearsAll || _rare?.Hearers.Of(property.Id) != null || property.HasChangedObservers || _record == 0 || ((FerroRecord*)_record)->IsWatched(property.Slot.Id);

        // ---- Values ------------------------------------------------------------------------------------------------------

        ref FerroHeld IFerroHolder.Held => ref _held;

        /// <summary>Keeps an object as long as FerroUI has it.</summary>
        internal FerroObjectForm KeepValue(object? value) => _held.Keep(value, WeakHandle);

        /// <summary>The item at a place, for a control with items: FerroUI knows them by that.</summary>
        internal virtual object? ItemAt(int place) => null;

        /// <summary>A value in the form it crosses in as one of .NET: an object lies here, or with the one that gave it.</summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal T FromForm<T>(StyledProperty<T> property, void* value)
            => !StyledProperty<T>.HasObjects ? Unsafe.ReadUnaligned<T>(value) : Object(property, (FerroObjectForm*)value);

        /// <summary>The value in a slot of this object.</summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal T Here<T>(StyledProperty<T> property, int slot) => FerroSlots.At(_address, slot) is var at && !StyledProperty<T>.HasObjects ? Unsafe.ReadUnaligned<T>(at) : Object(property, *(FerroObjectForm**)at);

        internal T Object<T>(StyledProperty<T> property, FerroObjectForm* form)
        {
            // FerroUI may have given its own property a value, of an element it made.
            if (form == null || form->Number == 0) return _isOfFerro && !property.IsElement ? property.OfFerro(this) : property.GetDefaultValue(this);
            var held = !property.IsElement ? _held.Read(in *form, WeakHandle) : form->Serial != 0 && GCHandle.FromIntPtr((nint)form->Serial).Target is { } known ? known : At((nint)form->Number);
            if (held is UnsetValueType) { FerroChanges.TakeIfPending(); held = Media.Described.Read(FerroImports.Describe<double>(FerroHandle, property.FerroPropertyId)); }
            return held is T typed ? typed : default!;
        }

        /// <summary>Whether FerroUI has the value itself, which it animates: the unset value is there for it.</summary>
        internal bool IsInFerro(void* form) => form != null && ((FerroObjectForm*)form)->Number != 0 && _held.Read(in *(FerroObjectForm*)form, WeakHandle) is UnsetValueType;

        private ValueStore _values => new(this);

        /// <summary>Gives a property its local value: where both sides have it, unless FerroUI has to hear of it at once.</summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal void Write<T>(StyledProperty<T> property, T value)
        {
            var (id, old) = (property.Slot.Id, default(T)!);
            int at = FerroSlots.SlotOf(_address, id);
            // A value in a slot is the local one, and the one the object has: the same again changes nothing.
            if (at >= 0 && !(StyledProperty<T>.HasObjects ? property.IsElement : ValueKind<T>.IsApart) && IsSame(old = Here(property, at), value)) return;
            var record = (FerroRecord*)_record;
            if (record == null || record->IsWatched(id) || property.AnswerFor(this, record->Class) is not (>= 0 and var answer)
                || !(StyledProperty<T>.HasObjects ? Replaces(property, old, value, at, answer) : Puts(property, old, value, at, answer))) WriteInFerro(property, value, isCurrent: false);
        }

        /// <summary>Whether a value takes the place of the one before for nothing: another object does not, also where it is equal.</summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        private protected static bool IsSame<T>(T old, T value) => typeof(T).IsValueType || value is string ? EqualityComparer<T>.Default.Equals(old, value) : ReferenceEquals(old, value);

        /// <summary>Writes a value that is no object: into the slot of the property, into a new one, or into one over the value of a style.</summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining), SkipLocalsInit]
        private bool Puts<T>(StyledProperty<T> property, T old, T value, int at, long answer)
        {
            ref readonly var slot = ref property.Slot;
            var record = (FerroRecord*)_record;
            bool isHeard = AvaloniaProperty.IsTold(answer) || record->IsHeard(slot.Id);
            ulong* room = stackalloc ulong[4];
            StyledProperty<T>.ToSlot(value, room);
            // One FerroUI changes too gets the value at once.
            if (property.NeedsSync && !TakesSync(property)) return false;
            // A number that is no member of an enumeration of FerroUI, which the answer has the count of, is refused there.
            if (typeof(T).IsEnum && slot.Kind == 1 && *room >= (ulong)answer >> 40) return false;
            if (at >= 0)
            {
                if (FerroSlots.IsLent(_address, at)) return false;
                Unsafe.CopyBlockUnaligned(FerroSlots.At(_address, at), room, (uint)StyledProperty<T>.SlotSize);
            }
            else if (FerroSlots.Add(_address, slot.Id, answer, room, StyledProperty<T>.SlotSize)) old = isHeard ? property.GetDefaultValue(this) : old;
            else if ((answer & 1L << 32) != 0 && FerroImports.SlotOver((void*)_address, slot.Address, slot.Kind, room) is not 0 and var over)
            {
                if (over == 1) return true;
                old = Unsafe.ReadUnaligned<T>(room);
            }
            else return false;
            FerroSlots.Changed(_address, record, (uint)answer & 0xff);
            if (property.NeedsSync) SyncPropertyToFerro(property, old, value);
            if (isHeard) Tell(property, old, value, answer);
            return true;
        }

        /// <summary>Puts another object into the place of the one a slot has.</summary>
        private bool Replaces<T>(StyledProperty<T> property, T old, T value, int at, long answer)
        {
            if (at < 0 || value is null || property.IsElement || property.NeedsSync && !TakesSync(property)) return false;
            var record = (FerroRecord*)_record;
            // The color of a brush that is one for good, or a text, waits beside it for the property of FerroUI until FerroUI looks at what changed (`Place` in
            // `managed_object.rs`), unless somebody there hears that at once. A record has room for one property.
            bool waits = (answer & 1L << 37) != 0 && !record->IsWatched(property.Place.OwnId) && (record->Dirty >> 16 is var other && (other == 0 || other == property.Place.OwnId));
            var text = typeof(T) == typeof(string) && waits ? Unsafe.As<T, string>(ref value) : null;
            if (text != null && !FerroChanges.HasRoom(text.Length) || FerroSlots.PlaceAt(_address, at) is var place && place == null) return false;
            ulong beside = text != null ? FerroChanges.Text(text) : waits && value is ISolidColorBrush brush and not AvaloniaObject ? 1UL << 32 | Media.NativeMedia.Paint(brush).Argb : 0;
            if (!_held.Replace(place, value, WeakHandle, beside)) return false;
            FerroSlots.Changed(_address, record, (uint)answer & 0xff | (beside != 0 ? property.Place.OwnId << 16 : 0));
            if (property.NeedsSync && beside == 0) SyncPropertyToFerro(property, old, value);
            Tell(property, old, value, answer);
            return true;
        }

        private void Tell<T>(StyledProperty<T> property, T old, T value, long answer)
        {
            if (EqualityComparer<T>.Default.Equals(old, value)) return;
            if (AvaloniaProperty.IsTold(answer) || HearsAll) RaisePropertyChanged(property, old, value, BindingPriority.LocalValue, true);
            else TellHearers(property, old, value, BindingPriority.LocalValue);
        }

        /// <summary>Puts an object where FerroUI has the one of a property (<see cref="Selecting.Place"/>), which nobody hears.</summary>
        private protected bool PutAt(FerroObjectForm* place, object? value)
        {
            if (place == null || value is null || !_held.Replace(place, value, WeakHandle, 0)) return false;
            FerroSlots.Changed(_address, (FerroRecord*)_record, 0);
            return true;
        }

        /// <summary>Gives FerroUI a value of this object. The change is told before this returns (<see cref="ValueChanged{T}"/>).</summary>
        [SkipLocalsInit]
        internal void WriteInFerro<T>(StyledProperty<T> property, T value, bool isCurrent)
        {
            ref readonly var slot = ref property.Slot;
            ulong* room = stackalloc ulong[4 + ToldNumbers], told = room + 4;
            property.ToForm(this, value, room);
            var record = (FerroRecord*)_record;
            // One call gives both properties their value, unless somebody in FerroUI hears that of the first at once.
            bool isBoth = StyledProperty<T>.HasObjects && property.Place.OwnKind != 0 && !isCurrent && record != null && TakesSync(property) && !record->IsWatched(slot.Id)
                && (property.Place.OwnKind < 8 || !EqualityComparer<T>.Default.Equals(GetValue(property), value))
                && GivesBeside(property, value, (FerroObjectForm*)room, record->IsHeard(slot.Id) || AvaloniaProperty.IsTold(property.AnswerFor(this, record->Class)) ? told : null);
            if (!isBoth) Answered(property, FerroImports.SlotWrite(There, slot.Address, slot.Kind, room, isCurrent, told), told);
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
            if (_rare?.Hearers.Of(property.Id) is not { } hearers) return;
            var args = property.TakeArgs() ?? new(this, property, default, default, priority);
            args.SetSender(this);
            (args.OldValue, args.NewValue, args.Priority) = (old, value, priority);
            hearers(this, args);
            (args.OldValue, args.NewValue) = (default, default);
            property.GiveArgs(args);
        }

        /// <summary>What a class of this package does with a change where the same class of Avalonia does not override
        /// <see cref="OnPropertyChanged"/>: a subclass compiled against Avalonia calls past such an override.</summary>
        private protected virtual void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change) { }

        // ---- The property of FerroUI beside one of .NET ------------------------------------------------------------------

        /// <summary>Whether FerroUI takes a value for the property beside one of .NET now, and does not change it itself meanwhile.</summary>
        private bool TakesSync(AvaloniaProperty property) => !property.IsReportedBy(this);

        /// <summary>Gives the property of FerroUI beside one of .NET its value.</summary>
        internal void SyncPropertyToFerro<T>(AvaloniaProperty property, T old, T value)
        {
            if (property.FerroPropertyId <= 0 || _ferroHandle == 0 || IsAdopted(property)) return;
            // One FerroUI changes too gets the value at once, after what waits: the answer is about the value .NET has then.
            bool isAtOnce = !TakesSync(property);
            if (isAtOnce) FerroChanges.TakeIfPending();
            Give(property, old, value);
            if (isAtOnce) FerroChanges.TakeIfPending();
        }

        private void Give<T>(AvaloniaProperty property, T old, T value)
        {
            if (property.Place.OwnKind != 0 && GivesBeside(property, value) || !typeof(T).IsPrimitive && Media.MediaParts.Give(this, property, old, value)) return;
            switch ((object?)value)
            {
                case Styling.ThemeVariant variant: FerroCalls.VariantRequest(There, variant.Number); break;
                case NumberFormatInfo numbers: FerroChanges.TakeIfPending(); FerroCulture.Give(_ferroHandle, property.FerroPropertyId, numbers); break;
                case Data.Converters.IValueConverter: Data.NativeBindings.Start(); goto default;
                default: GivesBeside(property, value); break;
            }
        }

        /// <summary>Gives the property of FerroUI beside one of .NET what a value is there, and <paramref name="kept"/> to the one of .NET, unless
        /// that has it: false for what FerroUI knows nothing of. <paramref name="told"/> has room for the change where somebody hears it.</summary>
        private bool GivesBeside<T>(AvaloniaProperty property, T value, FerroObjectForm* kept = null, ulong* told = null)
        {
            var (kind, bits, text) = Beside(property, value);
            if (kind < 0) return false;
            // No template is not the template of a theme.
            if (kind == 0 && property.Place.OwnKind == 9 && (kept != null || IsSet(property))) kind = 9;
            FerroObjectForm form;
            // The default of its class is no value of the object.
            if (kind == 8 && kept == null && !IsSet(property)) { form = KeepValue(value); bits = (ulong)&form; }
            var matrix = kind == 7 ? (Matrix)(object)value! : default;
            fixed (char* chars = text)
            {
                var own = new Counterpart { Property = property.Place.Own, Id = property.FerroPropertyId, Kind = kind, Value = text != null ? (ulong)chars : kind == 7 ? (ulong)&matrix : bits, Length = text?.Length ?? sizeof(Matrix) / sizeof(double) };
                Answered(property, FerroImports.SlotWriteBoth(There, kept != null || kind == 8 ? property.Slot.Address : null, kept, &own, told), told);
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
            if (property.Place.OwnKind == 3 && value is string given) return (3, 0, given);
            // A command and its parameter are the objects themselves (KEPT in slots.rs).
            if (property.Place.OwnKind == 12)
            {
                if (value is System.Windows.Input.ICommand) Input.NativeCommands.Start();
                return (value is null or UnsetValueType ? 0 : 8, 0, null);
            }
            if (property.Place.OwnKind is 8 or 9 or 10 && (object?)value is { } own and not UnsetValueType)
                return property.Place.OwnKind == 9 ? (9, (ulong)FerroElementBridge.TemplateId(own), null) : own is StyledElement { FerroHandle: not 0 and var element } ? (2, element, null)
                    : property.Place.OwnKind == 10 && OwnAssemblies.Contains(own.GetType()) ? (2, Media.NativeMedia.HandleOf(own), null) : (8, 0, null);
            bool isRead = property.FerroKind is FerroPropKind.String or FerroPropKind.Parsed or FerroPropKind.Enum;
            return (object?)value switch
            {
                // Null is a value where the default is another one, as of a check box with three states or the transition of a content.
                null when property.Place.OwnKind == 1 || property.Place.OwnKind != 9 && property.GetDefaultValueUntyped(GetType()) is not null => (2, 0, null),
                null or UnsetValueType => (typeof(IBrush).IsAssignableFrom(property.PropertyType) ? 2 : 0, 0, null),
                ISolidColorBrush brush and not AvaloniaObject when property.PropertyType != typeof(object) => (1, Media.NativeMedia.Paint(brush).Argb, null),
                bool state => (5, state ? 1UL : 0, null),
                double or float => (4, BitConverter.DoubleToUInt64Bits(Convert.ToDouble(value, CultureInfo.InvariantCulture)), null),
                int or long => (6, (ulong)Convert.ToInt64(value, CultureInfo.InvariantCulture), null),
                Enum when property.FerroKind is not (FerroPropKind.Enum or FerroPropKind.Parsed) => (6, (ulong)Convert.ToInt64(value, CultureInfo.InvariantCulture), null),
                Matrix => (7, 0, null),
                Data.Converters.IValueConverter => (8, 0, null),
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
            TextTrimming => value.ToString(),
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
            FollowedForm form = default;
            var expression = !property.IsDirect && binding is IFollowedBinding followed && followed.Followed(property, &form) is { } priority ? new FollowedExpression(followed, priority) : binding.CreateInstance(this, property, anchor);
            return Bind(property, expression, property.IsDirect ? BindingPriority.LocalValue : expression.DefaultPriority);
        }

        /// <summary>Has a property follow an expression, whose values are local ones, which this object has it for, or come at another priority.</summary>
        internal BindingExpressionBase Bind(AvaloniaProperty property, BindingExpressionBase expression, BindingPriority priority)
        {
            if (priority == BindingPriority.LocalValue)
            {
                _rare?.Bindings.Of(property.Id)?.Dispose();
                (_rare ??= new()).Bindings.At(property.Id) = expression;
            }
            else if (expression is not FollowedExpression)
            {
                property.Follow(this, expression, priority, 0, null);
                return expression;
            }
            expression.Attach(this, null, this, property, priority);
            expression.Start(produceValue: true);
            return expression;
        }

        void Data.Core.IBindingExpressionSink.OnChanged(BindingExpressionBase instance, bool hasValueChanged, bool hasErrorChanged)
        {
            var property = instance.TargetProperty!;
            if (hasValueChanged) property.RouteSetDirectValueUnchecked(this, instance);
            if (hasErrorChanged && ((IValueEntry)instance).GetDataValidationState(out var type, out var error)) UpdateDataValidation(property, type, error);
        }

        void Data.Core.IBindingExpressionSink.OnCompleted(BindingExpressionBase instance)
        {
            var property = instance.TargetProperty!;
            if (instance.IsDataValidationEnabled) UpdateDataValidation(property, BindingValueType.UnsetValue, null);
            if (!ReferenceEquals(_rare?.Bindings.Of(property.Id), instance)) return;
            _rare!.Bindings.At(property.Id) = null;
            ClearValue(property);
        }

        /// <summary>Has a property follow a binding at a priority. Where FerroUI asked for it, it has the <paramref name="number"/> for the values, and gets with the
        /// answer the form of the expression, which this object keeps as long as the store has the source, and the value there is at once.</summary>
        internal void Follow<T>(StyledProperty<T> property, BindingExpressionBase expression, BindingPriority priority, long number, Followed* answer)
        {
            var source = new ValueSource<T>(this, property, priority, number) { Expression = KeepValue(expression), Answer = answer };
            if (answer != null) answer->Expression = source.Expression;
            try
            {
                expression.Attach(source, null, this, property, priority);
                expression.Start(produceValue: true);
            }
            finally { source.Answer = null; }
        }

        /// <summary>A value at a priority, or a source of values for what follows an observable or a binding: what FerroUI has from it goes when it is disposed.</summary>
        internal sealed class ValueSource<T> : IDisposable, Data.Core.IBindingExpressionSink
        {
            private readonly WeakObject _owner;
            private readonly StyledProperty<T> _property;
            private readonly bool _validates;
            private FerroObjectForm _kept;
            private long _number;
            public FerroObjectForm Expression;
            /// <summary>Where the values go while FerroUI waits for the answer.</summary>
            public Followed* Answer;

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
                if (hasValueChanged) Give(owner, IValueEntry.TryGetValue<T>(instance, out var value), value);
                if (hasErrorChanged && _validates && ((IValueEntry)instance).GetDataValidationState(out var type, out var error)) owner.UpdateDataValidation(_property, type, error);
            }

            /// <summary>Gives FerroUI the value there is now, or that there is none.</summary>
            [SkipLocalsInit]
            private void Give(AvaloniaObject owner, bool hasValue, T value)
            {
                var answer = Answer;
                ulong* own = stackalloc ulong[4 + ToldNumbers], room = answer != null ? (ulong*)answer->Value : own;
                // Nobody has the object of an answer another one takes the place of, or of a value whose source ended meanwhile.
                if (answer != null && answer->State == 2) Forget(owner, room);
                if (hasValue) ToForm(owner, _property.Allowed(owner, value), room);
                if (answer != null) answer->State = hasValue ? 2 : 0;
                else if (FerroImports.StoreNext(_number, hasValue ? 2 : 0, room, own + 4) is not 1 and var status) owner.Answered(_property, status, own + 4);
                else if (hasValue) Forget(owner, room);
                FerroFreed.Take();
            }

            private void Forget(AvaloniaObject owner, void* room)
            {
                if (StyledProperty<T>.HasObjects && !_property.IsElement) owner._held.Empty(*(FerroObjectForm*)room);
            }

            public void Dispose()
            {
                if (Interlocked.Exchange(ref _number, 0) is not (not 0 and var number)) return;
                ulong* told = stackalloc ulong[ToldNumbers];
                if (!_owner.TryGetTarget(out var owner)) FerroNative.Check(FerroImports.StoreEnd(number));
                else
                {
                    if (_validates) owner.UpdateDataValidation(_property, BindingValueType.UnsetValue, null);
                    owner._held.Empty(in _kept);
                    owner._held.Empty(in Expression);
                    owner.Answered(_property, FerroImports.StoreEnd(number, told), told);
                }
                FerroFreed.Take();
            }
        }

        /// <summary>A source of the application as a binding, whose values a property has on the UI thread. It is none of the expressions one can ask for, so it
        /// has no priority of its own.</summary>
        internal sealed class Observed<T, TFrom>(AvaloniaProperty<T> property, IObservable<TFrom> source, Func<TFrom, Type, BindingValue<T>> read)
            : BindingExpressionBase(BindingPriority.Unset), PropertyStore.IValueEntry<T>, IObserver<TFrom>
        {
            private WeakObject _target;
            private ValueSource<T>? _to;
            private IDisposable? _subscription;
            private BindingValue<T> _value;
            private BindingValueType _state;

            internal override void Attach(Data.Core.IBindingExpressionSink sink, object? frame, AvaloniaObject target, AvaloniaProperty targetProperty, BindingPriority priority)
                => (_to, _target, TargetProperty, Priority, IsDataValidationEnabled) = (sink as ValueSource<T>, new(target), property, priority, property.GetMetadata(target).EnableDataValidation == true);

            internal override void Start(bool produceValue) => _subscription = source.Subscribe(this);
            private protected override void Unsubscribe() => Interlocked.Exchange(ref _subscription, null)?.Dispose();
            private protected override bool HasValue() => _value.HasValue;
            private protected override object? GetUntypedValue() => _value.Value;
            T PropertyStore.IValueEntry<T>.GetValue() => _value.Value;

            private protected override bool GetDataValidationState(out BindingValueType state, out Exception? error)
            {
                (state, error) = (_state, _value.Error);
                return IsDataValidationEnabled;
            }

            public void OnNext(TFrom value) => Take(read(value, property.PropertyType));
            private void Post(BindingValue<T> value) => Dispatcher.UIThread.Post(() => Take(value));

            private void Take(BindingValue<T> value)
            {
                if (value is { Type: BindingValueType.DoNothing } or { HasValue: true, Value: DoNothingType }) return;
                if (!Dispatcher.UIThread.CheckAccess()) Post(value);
                // The object may be gone before what it follows.
                else if (!_target.TryGetTarget(out var target)) Dispose();
                else if (property is DirectPropertyBase<T> direct) target.SetDirectValueUnchecked(direct, value is { HasValue: true, Value: UnsetValueType } ? BindingValue<T>.Unset : value);
                else
                {
                    var (styled, type) = ((StyledProperty<T>)property, value.Type);
                    // A local value the property does not take is its default, one of another priority an error of the binding.
                    if (_to != null && value.HasValue && styled.ValidateValue?.Invoke(value.Value) == false) value = BindingValue<T>.BindingError(new InvalidCastException($"'{value.Value}' is not a valid value."));
                    if (!value.HasValue && type != BindingValueType.DataValidationError) value = value.WithValue(styled.GetDefaultValue(target));
                    (_value, _state) = (value, _to != null ? value.Type : type);
                    if (_to is null || value.HasValue) (_to ?? (Data.Core.IBindingExpressionSink)target).OnChanged(this, value.HasValue, true);
                    _value = default;
                }
            }

            public void OnError(Exception error) => OnCompleted();
            public void OnCompleted() => (_to ?? (_target.TryGetTarget(out var target) ? (Data.Core.IBindingExpressionSink)target : null))?.OnCompleted(this);

            public override void Dispose()
            {
                Unsubscribe();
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

namespace Avalonia.PropertyStore
{
    /// <summary>The values of an object, by the names the original has for them in its store. Those are FerroUI's, whatever gives one; a local value of a
    /// binding goes where both sides have it, and any other binding is a source of FerroUI.</summary>
    internal readonly unsafe struct ValueStore(AvaloniaObject owner)
    {
        public AvaloniaObject Owner => owner;

        /// <summary>The frames of values that are applied: FerroUI does not give them to .NET yet.</summary>
        internal Diagnostics.ValueStoreDiagnostic GetStoreDiagnostic() => throw new NotSupportedException("The frames of values are FerroUI's.");

        // ---- Bindings ----------------------------------------------------------------------------------------------------

        public IDisposable AddBinding<T>(AvaloniaProperty<T> property, IObservable<T> source, BindingPriority priority = BindingPriority.LocalValue)
            => owner.Bind(property, new AvaloniaObject.Observed<T, T>(property, source, static (value, _) => value), priority);

        public IDisposable AddBinding<T>(AvaloniaProperty<T> property, IObservable<BindingValue<T>> source, BindingPriority priority = BindingPriority.LocalValue)
            => owner.Bind(property, new AvaloniaObject.Observed<T, BindingValue<T>>(property, source, static (value, _) => value), priority);

        public IDisposable AddBinding<T>(AvaloniaProperty<T> property, IObservable<object?> source, BindingPriority priority = BindingPriority.LocalValue)
            => owner.Bind(property, new AvaloniaObject.Observed<T, object?>(property, source, static (value, type) => BindingValue<T>.FromUntyped(value, type)), priority);

        internal BindingExpressionBase? GetExpression(AvaloniaProperty property)
        {
            if (owner._rare?.Bindings.Of(property.Id) is { } bound) return bound.DefaultPriority != BindingPriority.Unset ? bound : null;
            // Those of other priorities are kept with the object for the store.
            FerroFreed.Take();
            return ((IFerroHolder)owner).Held.Last<BindingExpressionBase>(known => known.DefaultPriority != BindingPriority.Unset && ReferenceEquals(known.TargetProperty, property))
                // FerroUI follows some for the setters of its styles.
                ?? (!property.IsDirect && FerroImports.StoreExpression(owner.There, property.Slot.Address) is not 255 and var given ? new FollowedExpression(null, (BindingPriority)(given - 1)) : null);
        }

        // ---- Values ------------------------------------------------------------------------------------------------------

        public object? GetValue(AvaloniaProperty property) => property.RouteGetValue(owner);

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public T GetValue<T>(StyledProperty<T> property)
        {
            ref readonly var slot = ref property.Slot;
            int at = FerroSlots.SlotOf(owner._address, slot.Id);
            if (at >= 0 && !(StyledProperty<T>.HasObjects ? property.IsElement : ValueKind<T>.IsApart)) return owner.Here(property, at);
            if (at >= 0 || FerroSlots.HasElsewhere(owner._address, slot.Id)) return Read(property);
            if (slot.Seen != null) return FerroSlots.Inherited(owner._address, in slot) is var seen && seen != null ? owner.FromForm(property, seen) : property.GetDefaultValue(owner);
            return StyledProperty<T>.HasObjects && owner._isOfFerro ? owner.Object(property, null) : property.GetDefaultValue(owner);
        }

        /// <summary>A value FerroUI looks for: one of a style or an animation, one too many for the slots, or one of another form.</summary>
        [MethodImpl(MethodImplOptions.NoInlining), SkipLocalsInit]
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
            if (priority != BindingPriority.LocalValue) return new AvaloniaObject.ValueSource<T>(owner, property, priority, value);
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
            FerroChanges.TakeIfPending();
            ulong* told = stackalloc ulong[AvaloniaObject.ToldNumbers];
            owner.Answered(property, FerroImports.SlotClear(owner.There, property.Slot.Address, told), told);
            FerroFreed.Take();
        }

        public void CoerceValue(AvaloniaProperty property)
        {
            if (!property.IsDirect) FerroNative.Check(FerroImports.StoreCoerce(owner.There, property.Slot.Address));
        }
    }
}
