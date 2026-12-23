#nullable enable
using Avalonia.PropertyStore;

namespace Avalonia
{
    /// <summary>An object with properties. FerroUI keeps the values, with their priorities, sources, coercion and inheritance (<c>store.rs</c>);
    /// this class reads them in the memory of FerroUI, writes them there or with one call, and tells the changes FerroUI reports.</summary>
    public unsafe partial class AvaloniaObject : IFerroHolder, Data.Core.IBindingExpressionSink
    {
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
            var handle = _isOfFerro ? _ferroHandle : Make();
            if (handle == 0) throw new InvalidOperationException($"FerroUI has no object for {GetType()}.");
            _ferroHandle = handle;
            if (_record == 0)
            {
                _weak = FerroWeak.For(this);
                _address = FerroElements.Add(WeakHandle, handle);
            }
        }

        /// <summary>The object of FerroUI is made already, for one without values that only hears of it.</summary>
        private protected AvaloniaObject(ulong handle)
        {
            (_ferroHandle, _weak) = (handle, FerroWeak.For(this));
            _address = FerroElements.Add(WeakHandle, handle);
            FerroElementBridge.Attach(handle, _weak, 0);
        }

        /// <summary>Makes the object of FerroUI: a type of FerroUI stands for each class of .NET. No class has a part in it, as one that stands in for another
        /// in a test would.</summary>
        private ulong Make()
        {
            FerroNative.EnsureUiInitialized();
            ref readonly var made = ref FerroClasses.Make(this);
            (_address, _record, _weak) = ((nint)made.Object, (nint)made.Record, GCHandle.FromIntPtr((nint)made.Record->Data));
            return made.Handle;
        }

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
        private protected ref int InitCount => ref _address != 0 ? ref *FerroSlots.InitCount(_address) : ref t_initCount;

        public Dispatcher Dispatcher => Dispatcher.UIThread;

        protected internal AvaloniaObject? InheritanceParent
        {
            get => Above(FerroTree.InheritanceParent);
            set { if (_address != 0) FerroNative.Check(FerroImports.StoreInherit((void*)_address, (void*)(value?._address ?? 0))); }
        }

        // ---- What few objects have ---------------------------------------------------------------------------------------

        internal sealed class Rare
        {
            /// <summary>The bindings, and the sources of the application, that give properties their local values.</summary>
            public Few<IDisposable> Bindings;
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
            AvaloniaProperty.FindAll(GetType());
            RequestHooks(FerroHooks.Bounds | FerroHooks.Places);
        }

        private void LetGo(EventHandler<AvaloniaPropertyChangedEventArgs>? handler)
        {
            if (_rare is { } rare) foreach (ref var one in rare.Hearers.All) one.Value -= handler;
        }

        private protected void Hear(AvaloniaProperty property)
        {
            Hear(1UL << (int)property.Slot.Id, 1U << (int)(property.Slot.Id >> 6));
            // A theme of FerroUI gives only the one beside it a value.
            if (property.Place.Paired != 0) Hear(1UL << (int)property.Place.OwnId, 1U << (int)(property.Place.OwnId >> 6));
        }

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
        [System.Diagnostics.CodeAnalysis.UnconditionalSuppressMessage("Trimming", "IL2075", Justification = "The answer is the same for a name that is gone.")] private protected bool IsOfApplication(string property)
            => !OwnAssemblies.Contains(GetType()) && !(GetType().GetProperty(property, System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic)?.DeclaringType is { } type && OwnAssemblies.Contains(type));

        /// <summary>Whether the class is one of an application that hears the changes of its properties.</summary>
        internal bool HearsInApplication => IsOfApplication((Action<AvaloniaPropertyChangedEventArgs>)OnPropertyChanged) || IsOfApplication((Action<AvaloniaPropertyChangedEventArgs>)OnPropertyChangedCore);

        /// <summary>Whether the class is one of an application that overrides the member that is called for the changes of one property.</summary>
        internal virtual bool OverridesMemberFor(AvaloniaProperty property) => false;
        /// <summary>Whether a class of this package reacts to the changes of a property itself: <c>tools/hears.py</c> writes the names from the handlers.</summary>
        internal virtual bool ReactsTo(string property) => false;

        /// <summary>Whether somebody hears a change of a property: where nobody does, nothing has to be made to tell it.</summary>
        internal bool IsHeard(AvaloniaProperty property) => HearsAll || _rare?.Hearers.Of(property.Id) != null || _record == 0
            || AvaloniaProperty.IsTold(property.AnswerFor(this, ((FerroRecord*)_record)->Class)) || property.IsDirect && property.HasChangedObservers;

        /// <summary>The same for a styled property the class itself hears: whether anybody else does, in .NET or in FerroUI.</summary>
        private protected bool IsHeardByOthers(AvaloniaProperty property) => HearsAll || _rare?.Hearers.Of(property.Id) != null || property.HasChangedObservers || _record == 0 || ((FerroRecord*)_record)->IsWatched(property.Slot.Id);

        // ---- Values ------------------------------------------------------------------------------------------------------

        ref FerroHeld IFerroHolder.Held => ref _held;

        Type? IFerroHolder.ClassEntry => ClassEntry;
        /// <summary>What a class overrides that others have a property of (<c>made_by_net</c> in <c>bind.json</c>): the type alone does not say that objects are made.</summary>
        internal virtual Type? ClassEntry => null;

        /// <summary>Keeps an object as long as FerroUI has it.</summary>
        internal FerroObjectForm KeepValue(object? value) => _held.Keep(value, WeakHandle);

        /// <summary>The object for a template of FerroUI, by its handle and its place.</summary>
        internal virtual object? TemplateOf(ulong handle, ulong place) => null;

        /// <summary>The item at a place, for a control with items: FerroUI knows them by that.</summary>
        internal virtual object? ItemAt(int place) => null;

        /// <summary>The list with those items, or with the pages: a control of the template shows it.</summary>
        internal virtual System.Collections.IEnumerable? GivenItems => null;

        /// <summary>A value in the form it crosses in as one of .NET: an object lies here, or with the one that gave it.</summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal T FromForm<T>(StyledProperty<T> property, void* value)
            => !StyledProperty<T>.HasObjects ? Unsafe.ReadUnaligned<T>(value) : Object(property, (FerroObjectForm*)value);

        /// <summary>A value FerroUI tells of a change, where none is the default value: what it shows there itself has a number (<see cref="Shown"/>).</summary>
        internal T FromTold<T>(StyledProperty<T> property, void* value)
            => StyledProperty<T>.HasObjects && ((FerroObjectForm*)value)->Number == 0 ? property.GetDefaultValue(this) : FromForm(property, value);

        /// <summary>The value in a slot of this object.</summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal T Here<T>(StyledProperty<T> property, int slot) => FerroSlots.At(_address, slot) is var at && !StyledProperty<T>.HasObjects ? Unsafe.ReadUnaligned<T>(at) : Object(property, *(FerroObjectForm**)at);

        /// <summary>Whether this object has an object as the value of a property of .NET here, not only FerroUI in the one beside it.</summary>
        internal bool Has<T>(StyledProperty<T> property, object? value) where T : class? => FerroSlots.SlotOf(_address, property.Slot.Id) is >= 0 and var at && ReferenceEquals(Here(property, at), value);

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
                || !(StyledProperty<T>.HasObjects ? Replaces(property, old, value, at, answer) : Puts(property, old, value, at, answer))) WriteInFerro(property, value);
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
            // A number that is no member of an enumeration of FerroUI, which the answer has the count of, is refused there.
            if (typeof(T).IsEnum && slot.Kind == 1 && *room >= (ulong)answer >> 40) return false;
            int how = FerroSlots.Put(_address, in slot, room, StyledProperty<T>.SlotSize, at, answer);
            if (how is FerroSlots.Left or FerroSlots.Same) return how == FerroSlots.Same;
            if (how != FerroSlots.Over) old = how == FerroSlots.Given ? Unsafe.ReadUnaligned<T>(room) : isHeard ? property.GetDefaultValue(this) : old;
            FerroSlots.Changed(_address, record, (uint)answer & 0xff);
            if (property.NeedsSync) SyncPropertyToFerro(property, old, value);
            if (isHeard) Tell(property, old, value, answer);
            return true;
        }

        /// <summary>Puts another object into the place of the one a slot has.</summary>
        private bool Replaces<T>(StyledProperty<T> property, T old, T value, int at, long answer)
        {
            if (at < 0 || value is null || property.IsElement) return false;
            var record = (FerroRecord*)_record;
            // The color of a brush that is one for good, or a text, waits beside it for the property of FerroUI until FerroUI looks at what changed (`Place` in
            // `managed_object.rs`), unless somebody there hears that at once. A record has room for one property.
            bool waits = (answer & 1L << 37) != 0 && !record->IsWatched(property.Place.OwnId) && (record->Dirty >> 16 is var other && (other == 0 || other == property.Place.OwnId));
            var text = typeof(T) == typeof(string) && waits ? Unsafe.As<T, string>(ref value) : null;
            if (text != null && !FerroChanges.HasRoom(text.Length) || FerroSlots.PlaceAt(_address, at) is var place && place == null) return false;
            ulong beside = text != null ? FerroChanges.Text(text) : waits && value is ISolidColorBrush brush and not AvaloniaObject ? 1UL << 32 | Media.NativeMedia.Known(brush) : 0;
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

        /// <summary>Gives the object a value FerroUI has.</summary>
        internal void Adopt<T>(StyledProperty<T> property, T value) => WriteInFerro(property, value, how: 2);

        /// <summary>Gives FerroUI a value of this object: a local one, the current one (1), or a local one the property of FerroUI beside it has already (2). The
        /// change is told before this returns (<see cref="ValueChanged{T}"/>).</summary>
        [SkipLocalsInit]
        internal void WriteInFerro<T>(StyledProperty<T> property, T value, int how = 0)
        {
            ref readonly var slot = ref property.Slot;
            ulong* room = stackalloc ulong[4 + ToldNumbers], told = room + 4;
            property.ToForm(this, value, room);
            var record = (FerroRecord*)_record;
            // One call gives both properties their value, unless somebody in FerroUI hears that of the first at once.
            bool isBoth = StyledProperty<T>.HasObjects && property.Place.OwnKind != 0 && how == 0 && record != null && !record->IsWatched(slot.Id)
                && (property.Place.OwnKind < 8 || !EqualityComparer<T>.Default.Equals(GetValue(property), value))
                && GivesBeside(property, value, (FerroObjectForm*)room, record->IsHeard(slot.Id) || AvaloniaProperty.IsTold(property.AnswerFor(this, record->Class)) ? told : null);
            if (!isBoth) WriteForm(property, room, how, told);
            if (!StyledProperty<T>.HasObjects) return;
            GC.KeepAlive(value);
            FerroFreed.Take();
            if (property.IsElement) OnElementWritten();
        }

        /// <summary>Writes a value in its form. What is the same for all types of values is apart from the generic members: a program has it once.</summary>
        private void WriteForm(AvaloniaProperty property, ulong* room, int how, ulong* told)
            => Answered(property, FerroImports.SlotWrite(There, property.Slot.Address, property.Slot.Kind, room, how, told), told);

        /// <summary>FerroUI gave a property another value, whatever made it do so.</summary>
        internal void ValueChanged<T>(StyledProperty<T> property, T old, T value, BindingPriority priority, bool isEffective, bool isGiven)
        {
            // FerroUI tells objects apart, .NET what they are: an equal one is no change.
            if (StyledProperty<T>.HasObjects && EqualityComparer<T>.Default.Equals(old, value)) return;
            if (isEffective && IsForHearers(property, StyledProperty<T>.HasObjects && !isGiven))
            {
                TellHearers(property, old, value, priority);
                return;
            }
            if (isEffective && property.NeedsSync && !isGiven)
            {
                SyncPropertyToFerro(property, old, value);
                // A class of FerroUI may have made another value of it (`take_coerced` in `store.rs`).
                if (StyledProperty<T>.HasObjects && EqualityComparer<T>.Default.Equals(old, value = GetValue(property))) return;
            }
            if (!typeof(T).IsValueType && property.IsElement && isEffective)
            {
                ElementValueChanged(old, value);
                if (!IsHeard(property)) return;
            }
            RaisePropertyChanged(property, old, value, priority, isEffective);
        }

        /// <summary>Whether a change is for those alone who hear this property. FerroUI itself may hear the value, as for a binding between two elements: in .NET nobody does.
        /// An object no class names is told in any case, unless FerroUI has it from its own property: a child has an owner to tell.</summary>
        private bool IsForHearers(AvaloniaProperty property, bool isUntoldObject)
            => (FerroRecord*)_record is var record && record != null && !HearsAll && !(isUntoldObject && (property.IsElement || property.Inherits || property.NeedsSync))
                && !AvaloniaProperty.IsTold(property.AnswerFor(this, record->Class));

        /// <summary>A property shows a value FerroUI has beside it now, or showed one before: a theme of FerroUI gave it (<c>shown.rs</c>).</summary>
        internal void Shown<T>(StyledProperty<T> property, BindingPriority priority, int flags, ulong* values)
        {
            if ((flags & (4 | 256)) == 0 && property.NeedsSync) SyncPropertyToFerro(property, default(T)!, FromTold(property, values + 4));
            if (!IsHeard(property)) return;
            var change = new ShownChange<T>(this, property, priority, flags, values);
            // What FerroUI showed and an object of .NET may be equal for .NET, as an item and the data context of its container: that is no change.
            if ((flags & (128 | 256)) is 128 or 256 && values[(flags & 128) != 0 ? 4 : 0] != 0 && EqualityComparer<T>.Default.Equals(change.OldValue.Value, change.NewValue.Value)) return;
            RaisePropertyChanged(change, new PropertyChangedEventArgs(property.Name));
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

        /// <summary>Gives the property of FerroUI beside one of .NET its value. What is no number is an object from here on: a program has the code once, not for
        /// each type of value.</summary>
        internal void SyncPropertyToFerro<T>(AvaloniaProperty property, T old, T value)
        {
            if (_ferroHandle == 0 || property.FerroPropertyId <= 0) return;
            if (typeof(T) == typeof(double)) GivesBeside(property, 4, Unsafe.As<T, ulong>(ref value), null, null, null, null);
            else if (typeof(T) == typeof(bool)) GivesBeside(property, 5, Unsafe.As<T, byte>(ref value), null, null, null, null);
            else if (typeof(T) == typeof(int)) GivesBeside(property, 6, (ulong)Unsafe.As<T, int>(ref value), null, null, null, null);
            else SyncObjectToFerro(property, typeof(T).IsValueType ? null : (object?)old, value);
        }

        /// <summary>What gives FerroUI the parts of a collection, and the conventions for numbers, and what has it call converters and bindings: they come with the first property that
        /// has such values (<c>brought</c> in bind.json), so that a program without one has no code for them.</summary>
        internal static Func<AvaloniaObject, AvaloniaProperty, object?, object?, bool>? GivesParts;
        private static Action<ulong, long, NumberFormatInfo>? s_givesNumberFormat;
        private static Action? s_startsBindings;

        internal static T BringNumberFormats<T>(T property) where T : AvaloniaProperty
        {
            s_givesNumberFormat = FerroCulture.Give;
            return property;
        }

        internal static T BringBindings<T>(T property) where T : AvaloniaProperty
        {
            s_startsBindings = Data.NativeBindings.Start;
            return property;
        }

        private void SyncObjectToFerro(AvaloniaProperty property, object? old, object? value)
        {
            if (property.Place.OwnKind != 0 && GivesBeside(property, value) || GivesParts?.Invoke(this, property, old, value) == true) return;
            switch (value)
            {
                case Styling.ThemeVariant variant: FerroCalls.VariantRequest(There, variant.Number); break;
                case NumberFormatInfo numbers: FerroChanges.TakeIfPending(); s_givesNumberFormat?.Invoke(_ferroHandle, property.FerroPropertyId, numbers); break;
                default: GivesBeside(property, value); break;
            }
        }

        /// <summary>Gives the property of FerroUI beside one of .NET what a value is there, and <paramref name="kept"/> to the one of .NET, unless
        /// that has it: false for what FerroUI knows nothing of. <paramref name="told"/> has room for the change where somebody hears it.</summary>
        private bool GivesBeside(AvaloniaProperty property, object? value, FerroObjectForm* kept = null, ulong* told = null)
        {
            var (kind, bits, text) = Beside(property, value);
            if (kind < 0) return false;
            GivesBeside(property, kind, bits, text, value, kept, told);
            return true;
        }

        private void GivesBeside(AvaloniaProperty property, int kind, ulong bits, string? text, object? value, FerroObjectForm* kept, ulong* told)
        {
            // None that an application gives is not what a theme gives.
            if (kind == 0 && value is null && (kept != null || IsSet(property))) kind = property.Place.OwnKind == 9 ? 9 : 2;
            FerroObjectForm form;
            // The default of its class is no value of the object.
            if (kind == 8 && kept == null && !IsSet(property)) { form = KeepValue(value); bits = (ulong)&form; }
            var matrix = kind == 7 ? (Matrix)value! : default;
            fixed (char* chars = text)
            {
                var own = new Counterpart { Property = property.Place.Own, Id = property.FerroPropertyId, Kind = kind, Value = text != null ? (ulong)chars : kind == 7 ? (ulong)&matrix : bits, Length = text?.Length ?? sizeof(Matrix) / sizeof(double) };
                Answered(property, FerroImports.SlotWriteBoth(There, kept != null || kind == 8 ? property.Slot.Address : null, kept, &own, told), told);
            }
            GC.KeepAlive(value);
            FerroFreed.Take();
        }

        /// <summary>What a value of .NET is in FerroUI (<c>Counterpart</c> in <c>slots.rs</c>): the kind with its bits or its text, or -1.</summary>
        private (int Kind, ulong Bits, string? Text) Beside(AvaloniaProperty property, object? value)
        {
            if (s_startsBindings is { } starts && value is Data.Converters.IValueConverter or Data.BindingBase) starts();
            if (property.Place.OwnKind == 3 && value is string given) return (3, 0, given);
            // A command and its parameter are the objects themselves (KEPT in slots.rs).
            if (property.Place.OwnKind == 12)
            {
                if (value is System.Windows.Input.ICommand) Input.NativeCommands.Start();
                return (value is null or UnsetValueType ? 0 : 8, 0, null);
            }
            if (property.Place.OwnKind is 8 or 9 or 10 && value is { } own and not UnsetValueType)
                return property.Place.OwnKind == 9 ? (9, (ulong)FerroElementBridge.TemplateId(own), null) : own is StyledElement { FerroHandle: not 0 and var element } ? (2, element, null)
                    : property.Place.OwnKind == 10 && OwnAssemblies.Contains(own.GetType()) ? (2, Media.NativeMedia.HandleOf(own), null) : (8, 0, null);
            bool isAny = property.PropertyType == typeof(object);
            return value switch
            {
                // Null is a value where the default is another one, as of a check box with three states or the transition of a content.
                null when property.Place.OwnKind == 1 || property.Place.OwnKind != 9 && property.GetDefaultValueUntyped(GetType()) is not null => (2, 0, null),
                null or UnsetValueType => (typeof(IBrush).IsAssignableFrom(property.PropertyType) ? 2 : 0, 0, null),
                ISolidColorBrush brush and not AvaloniaObject when !isAny => (1, Media.NativeMedia.Known(brush), null),
                bool state => (5, state ? 1UL : 0, null),
                double or float => (4, BitConverter.DoubleToUInt64Bits(Convert.ToDouble(value, CultureInfo.InvariantCulture)), null),
                int or long => (6, (ulong)Convert.ToInt64(value, CultureInfo.InvariantCulture), null),
                Enum when isAny => (6, (ulong)Convert.ToInt64(value, CultureInfo.InvariantCulture), null),
                Matrix => (7, 0, null),
                Data.Converters.IValueConverter => (8, 0, null),
                { } other when Media.NativeMedia.HandleOf(other) is not 0 and var known => (2, known, null),
                { } other when TextOf(other, !isAny) is { } text => (3, 0, text),
                _ => (-1, 0, null),
            };
        }

        /// <summary>The text FerroUI reads a value from, as markup has it; null for one only .NET knows. A property with values of any type has no text to
        /// read for a structure: <paramref name="isRead"/> says that one with values of its type has.</summary>
        internal static string? TextOf(object value, bool isRead = true) => value switch
        {
            string text => text,
            char letter => letter == 0 ? "" : letter.ToString(),
            IFerroWords own when OwnAssemblies.Contains(own.GetType()) => own.Words,
            TextTrimming => value.ToString(),
            CultureInfo culture => culture.Name,
            IEnumerable<FontFeature> features => string.Join(",", features),
            // The same in every culture, as FerroUI reads it with its own.
            DateTime or DateTimeOffset => ((IFormattable)value).ToString("o", CultureInfo.InvariantCulture),
            decimal or TimeSpan => ((IFormattable)value).ToString(null, CultureInfo.InvariantCulture),
            IFormattable formattable when isRead => formattable.ToString(null, CultureInfo.InvariantCulture),
            ValueType when isRead => value.ToString(),
            _ => WordsOf?.Invoke(value),
        };

        /// <summary>The words of a value of a class of an application, once there is a property with such values (<c>brought</c> in bind.json).</summary>
        internal static Func<object, string?>? WordsOf;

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
            if (priority == BindingPriority.LocalValue) Begin(property, expression);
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

        void Data.Core.IBindingExpressionSink.OnCompleted(BindingExpressionBase instance) => End(instance.TargetProperty!, instance, instance.IsDataValidationEnabled);

        /// <summary>A property has its local value from another source from now on, or from this one no more.</summary>
        private void Begin(AvaloniaProperty property, IDisposable source)
        {
            _rare?.Bindings.Of(property.Id)?.Dispose();
            (_rare ??= new()).Bindings.At(property.Id) = source;
        }

        private void End(AvaloniaProperty property, IDisposable source, bool isValidated)
        {
            if (isValidated) UpdateDataValidation(property, BindingValueType.UnsetValue, null);
            if (!ReferenceEquals(_rare?.Bindings.Of(property.Id), source)) return;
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

            /// <summary>What takes the values, by the <paramref name="number"/> FerroUI has for them where it asked. A single value has no errors.</summary>
            public ValueSource(AvaloniaObject owner, StyledProperty<T> property, BindingPriority priority, long number = 0, bool isSingle = false)
            {
                (_owner, _property) = (new(owner), property);
                _validates = !isSingle && property.GetMetadata(owner).EnableDataValidation == true;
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
            internal void Give(AvaloniaObject owner, bool hasValue, T value)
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

        /// <summary>A source of the application, whose values a property has on the UI thread: as its local one, or at another priority.</summary>
        internal sealed class Observed<T, TFrom> : IObserver<TFrom>, IDisposable
        {
            private readonly WeakObject _target;
            private readonly AvaloniaProperty<T> _property;
            private readonly ValueSource<T>? _to;
            private readonly bool _validates;
            private IDisposable? _subscription;

            public Observed(AvaloniaObject target, AvaloniaProperty<T> property, IObservable<TFrom> source, BindingPriority priority)
            {
                (_target, _property, _validates) = (new(target), property, property.GetMetadata(target).EnableDataValidation == true);
                if (priority == BindingPriority.LocalValue) target.Begin(property, this);
                else _to = new(target, (StyledProperty<T>)property, priority) { Expression = target.KeepValue(this) };
                _subscription = source.Subscribe(this);
            }

            /// <summary>A value of the type of the property, one that says what it is, or any other, which is converted.</summary>
            public void OnNext(TFrom value) => Take(typeof(TFrom) == typeof(T) && typeof(T) != typeof(object) ? new((T)(object?)value!) : value is BindingValue<T> given ? given : BindingValue<T>.FromUntyped(value, _property.PropertyType));
            private void Post(BindingValue<T> value) => Dispatcher.UIThread.Post(() => Take(value));

            private void Take(BindingValue<T> value)
            {
                if (value is { Type: BindingValueType.DoNothing } or { HasValue: true, Value: DoNothingType }) return;
                if (!Dispatcher.UIThread.CheckAccess()) Post(value);
                // The object may be gone before what it follows.
                else if (!_target.TryGetTarget(out var target)) Dispose();
                else if (_property is not StyledProperty<T> styled) target.SetDirectValueUnchecked((DirectPropertyBase<T>)_property, value is { HasValue: true, Value: UnsetValueType } ? BindingValue<T>.Unset : value);
                else
                {
                    // A local value the property does not take is its default, one of another priority an error of the binding.
                    if (_to != null && value.HasValue && styled.ValidateValue?.Invoke(value.Value) == false) value = BindingValue<T>.BindingError(new InvalidCastException($"'{value.Value}' is not a valid value."));
                    var type = value.Type;
                    if (!value.HasValue && type != BindingValueType.DataValidationError) value = value.WithValue(styled.GetDefaultValue(target));
                    if (value.HasValue && _to != null) _to.Give(target, true, value.Value);
                    else if (value.HasValue) target.SetValue(styled, styled.Allowed(target, value.Value));
                    if (_validates) target.UpdateDataValidation(styled, _to != null ? value.Type : type, value.Error);
                }
            }

            public void OnError(Exception error) => OnCompleted();

            public void OnCompleted()
            {
                if (_to != null) _to.Dispose();
                else if (_target.TryGetTarget(out var target)) target.End(_property, this, _validates);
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

namespace Avalonia.PropertyStore
{
    using Avalonia.Diagnostics;

    /// <summary>The values of an object, by the names the original has for them in its store. Those are FerroUI's, whatever gives one; a local value of a
    /// binding goes where both sides have it, and any other binding is a source of FerroUI.</summary>
    internal readonly unsafe struct ValueStore(AvaloniaObject owner)
    {
        public AvaloniaObject Owner => owner;

        /// <summary>The frames of values as they are now, in one block of FerroUI: each has its values after it, or is of a style of .NET, which has setters.</summary>
        internal ValueStoreDiagnostic GetStoreDiagnostic()
        {
            FerroChanges.TakeIfPending();
            var all = FerroImports.StoreFrames<FrameForm>((nint)owner.There);
            var (frames, values) = (new List<IValueFrameDiagnostic>(), new List<ValueEntryDiagnostic>());
            fixed (FrameForm* first = all)
                for (var form = first; form < first + all.Length; form++)
                {
                    var value = NativeResources.Read(&form->Value);
                    if (form->What >= 0) frames.Add(new AppliedFrame(value, (IValueFrameDiagnostic.FrameType)form->What, form->IsActive, (BindingPriority)form->Priority, form->Number == 0 ? values = [] : Setters((StyleBase)value!)));
                    else if ((form->Number != 0 ? AvaloniaProperty.OfNumber(form->Number) : AvaloniaPropertyRegistry.Instance.FindRegistered(FerroClasses.ClassOf((nint)form->Class) ?? owner.GetType(), Encoding.UTF8.GetString(form->Name, form->Length))) is { } property)
                        values.Add(new(property, NativeResources.TryTake(property.PropertyType, value, out var made) ? made : value));
                }
            return new(frames);

            static IEnumerable<ValueEntryDiagnostic> Setters(StyleBase style) => style.Setters.OfType<Setter>().Where(static setter => setter.Property != null).Select(static setter => new ValueEntryDiagnostic(setter.Property!, setter.Value));
        }

        // ---- Bindings ----------------------------------------------------------------------------------------------------

        public IDisposable AddBinding<T, TFrom>(AvaloniaProperty<T> property, IObservable<TFrom> source, BindingPriority priority = BindingPriority.LocalValue)
            => new AvaloniaObject.Observed<T, TFrom>(owner, property, source, priority);

        internal BindingExpressionBase? GetExpression(AvaloniaProperty property)
        {
            if (owner._rare?.Bindings.Of(property.Id) is { } bound) return bound as BindingExpressionBase;
            // Those of other priorities are kept with the object for the store.
            FerroFreed.Take();
            return ((IFerroHolder)owner).Held.Last<BindingExpressionBase>(known => ReferenceEquals(known.TargetProperty, property))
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
            if (slot.Seen != null) return FerroSlots.Inherited(owner._address, in slot) is var seen && seen != null ? owner.FromForm(property, seen) : slot.Seen[2] != 0 ? property.OfFerro(owner) : property.GetDefaultValue(owner);
            if (!StyledProperty<T>.HasObjects) return property.GetDefaultValue(owner);
            return owner._isOfFerro ? owner.Object(property, null) : MayHaveBeside(property) ? Read(property) : property.GetDefaultValue(owner);
        }

        /// <summary>A value FerroUI looks for: one of a style or an animation, one too many for the slots, or one of another form.</summary>
        [MethodImpl(MethodImplOptions.NoInlining), SkipLocalsInit]
        private T Read<T>(StyledProperty<T> property)
        {
            ulong* room = stackalloc ulong[4];
            int whose = FerroImports.SlotRead(owner.There, property.Slot.Address, property.Slot.Kind, room);
            return whose == 2 ? property.OfFerro(owner) : whose >= 0 ? owner.FromForm(property, room) : property.GetDefaultValue(owner);
        }

        /// <summary>Whether a theme of FerroUI, or a class, may have given the property beside one of .NET a value.</summary>
        private bool MayHaveBeside(AvaloniaProperty property) => property.Place.Paired != 0 && FerroSlots.MayHave(owner.NativeAddress, property.Place.OwnId);

        public Optional<T> GetBaseValue<T>(StyledProperty<T> property)
        {
            ulong* room = stackalloc ulong[4];
            return FerroImports.StoreBase(owner.There, property.Slot.Address, property.Slot.Kind, room) ? owner.FromForm(property, room) : default(Optional<T>);
        }

        /// <summary>The priority of a value and 1, or 255 for none, with 256 for an animated one, 512 for one that is set and 1024 for a current value over it.</summary>
        private int StateOf(AvaloniaProperty property) => property.IsDirect ? 0 : FerroImports.StoreState(owner.There, property.Slot.Address);
        public bool IsAnimating(AvaloniaProperty property) => (StateOf(property) & 256) != 0;
        public bool IsSet(AvaloniaProperty property) => !property.IsDirect && (FerroSlots.MayHave(owner.NativeAddress, property.Slot.Id) || MayHaveBeside(property)) && (StateOf(property) & 512) != 0;

        public AvaloniaPropertyValue GetDiagnostic(AvaloniaProperty property)
        {
            int state = StateOf(property);
            return new(property, GetValue(property), (state & 255) == 255 ? BindingPriority.Unset : (BindingPriority)((state & 255) - 1), null, (state & 1024) != 0);
        }

        public IDisposable? SetValue<T>(StyledProperty<T> property, T value, BindingPriority priority)
        {
            if (property.ValidateValue?.Invoke(value) == false) throw new ArgumentException($"{value} is not a valid value for '{property.Name}.");
            var source = priority != BindingPriority.LocalValue ? new AvaloniaObject.ValueSource<T>(owner, property, priority, isSingle: true) : null;
            if (source is null) owner.Write(property, value);
            else source.Give(owner, true, value);
            return source;
        }

        public void SetCurrentValue<T>(StyledProperty<T> property, T value) => owner.WriteInFerro(property, value, how: 1);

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
