#nullable enable
using System.Collections.Concurrent;

namespace Avalonia
{
    /// <summary>The assemblies of this package: what they declare is a member of FerroUI.</summary>
    internal static class OwnAssemblies
    {
        private static readonly ConcurrentDictionary<Type, bool> s_known = new();
        private static readonly HashSet<string> s_linked = new(StringComparer.Ordinal);

        /// <summary>Takes the names of the classes of an assembly that are the source of Avalonia: they do in .NET what they do, as those of an application.</summary>
        public static void Linked(string[] types)
        {
            s_linked.UnionWith(types);
            s_known.Clear();
        }

        public static bool Contains(Type type) => s_known.GetOrAdd(type, static type => !s_linked.Contains(type.FullName ?? "") && type.Assembly.GetName().Name
            is "Avalonia.Base" or "Avalonia.Controls" or "Avalonia.Controls.ColorPicker" or "Avalonia.Dialogs" or "Avalonia.Markup" or "Avalonia.Markup.Xaml"
            or "Avalonia.Themes.Fluent" or "Avalonia.Themes.Simple" or "Avalonia.Desktop" or "Avalonia.Headless" or "Avalonia.OpenGL");
    }

    /// <summary>What FerroUI has for a property. The original has the rest (<c>originals.json</c>): what a property is, and its metadata.</summary>
    public abstract unsafe partial class AvaloniaProperty
    {
        // ---- The property of FerroUI -------------------------------------------------------------------------------------

        private long _ferroId = -1;
        private protected PropertyPlace _place;
        /// <summary>Every property of .NET that has a number, at that number.</summary>
        internal static AvaloniaProperty?[] Numbered { get; private set; } = new AvaloniaProperty?[1024];

        /// <summary>The number of the property of FerroUI of this name, 0 for none. That one an application or a library registers has the name of
        /// one means nothing. The table has no names of a class that is in a crate beside the others: FerroUI is asked.</summary>
        internal long FerroPropertyId => _ferroId >= 0 ? _ferroId : FindFerroId();
        internal FerroPropKind FerroKind { get; private set; }

        private long FindFerroId()
        {
            if (!OwnAssemblies.Contains(OwnerType)) return _ferroId = 0;
            if (!FerroIds.TryGetProperty(OwnerType.Name, Name, out long id, out var kind) && !FerroIds.TryGetProperty([], Name, out id, out kind)) return _ferroId = FerroImports.TypeBeside(OwnerType.Name) > 0 ? FerroNative.ResolvePropertyId(Name) : 0;
            FerroKind = kind;
            return _ferroId = id != 0 || kind == 0 ? id : FerroImports.PropertyNumber($"{OwnerType.Name}.{Name}");
        }

        /// <summary>The property of FerroUI that has the values: the one of the same name where its values have a form both sides know, else one
        /// of its own.</summary>
        internal ref readonly FerroSlotProperty Slot
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get
            {
                if (_place.Slot.Address == null) FindPlace();
                return ref _place.Slot;
            }
        }

        /// <summary>FerroUI has another property of this name, which gets each value too.</summary>
        internal bool NeedsSync => _place.Beside != 0;
        /// <summary>Whether FerroUI has a property beside this one, with a slot in its store.</summary>
        private bool IsInStore => Slot.Address != null && NeedsSync;
        internal ref readonly PropertyPlace Place => ref _place;
        /// <summary>The value is an element FerroUI has as the value of its property, too: there is no other one to keep in step.</summary>
        internal bool IsElement => _place.Slot.Kind == ValueKind<object>.Element;

        private protected bool _isThere;
        /// <summary>Whether FerroUI has the value of this direct property, and tells its changes.</summary>
        internal bool IsThere => _isThere && (_place.Slot.Address != null || FindPlace());

        internal static AvaloniaProperty OfNumber(int number) => Numbered[number]!;

        /// <summary>The number of this object: the <c>Id</c>, but for a property with another owner, which has that of the first one.</summary>
        internal int Number { get; }

        private int TakeNumber()
        {
            lock (s_defaults)
            {
                if (++s_nextId == Numbered.Length) Numbered = [.. Numbered, .. new AvaloniaProperty?[s_nextId]];
                Numbered[s_nextId] = this;
                return s_nextId;
            }
        }

        /// <summary>Has FerroUI give the property its place, in one call: false for a direct one FerroUI has no values for.</summary>
        private bool FindPlace()
        {
            if (IsDirect && !_isThere) throw new InvalidOperationException($"{OwnerType.Name}.{Name} is a direct property: its object has the value.");
            FerroNative.EnsureLoaded();
            ulong* room = stackalloc ulong[4];
            *room = 0;
            bool isKnown = FerroPropertyId > 0;
            uint flags = (Inherits ? 1u : 0) | (IsDirect ? 4u : 0) | (isKnown ? 8u : 0) | (PropertyType.IsEnum && FerroEnums.AreSame(PropertyType.FullName!) ? 16u : 0);
            // What may be an element is none FerroUI keeps for a style.
            if (Inherits || PropertyType != typeof(object) && !typeof(Visual).IsAssignableFrom(PropertyType)) flags |= 32;
            // One added to another class is the same property, for which FerroUI may have one of its own there.
            var first = IsDirect && OfNumber(Id) is var known && known != this && known.IsThere ? known._place.Slot : default;
            var form = new PropertyForm { Class = isKnown || IsDirect ? null : (void*)FerroClasses.Of(OwnerType), Default = room, First = first.Address != null ? &first : null, Kind = KindOf(room), Flags = flags, Number = IsDirect ? Id : Number };
            fixed (PropertyPlace* place = &_place)
                if (!FerroImports.Property(OwnerType.FullName, Name, &form, place)) return IsDirect ? _isThere = false : throw new InvalidOperationException($"FerroUI has no place for the values of {OwnerType.Name}.{Name}.");
            if (IsDirect && _isHeard) FerroImports.Heard(_place.Slot.Answers);
            foreach (var type in _metadata.Keys) TellClass(type);
            return true;
        }

        /// <summary>The kind of the values, and for FerroUI the default, which is one FerroUI knows where it is no object.</summary>
        private protected virtual uint KindOf(void* room) => 0;
        /// <summary>Gives FerroUI the default a class of an application has, and has it ask this property what a value is coerced to for one that coerces.</summary>
        private protected virtual void TellClass(Type type) { }

        /// <summary>FerroUI gave an object another value.</summary>
        internal virtual void ValueChanged(AvaloniaObject target, BindingPriority priority, int flags, nint values) { }
        internal virtual bool Coerce(AvaloniaObject target, nint value) => false;
        internal virtual void Follow(AvaloniaObject target, BindingExpressionBase expression, BindingPriority priority, long number, Followed* answer) => throw new InvalidOperationException($"{this} has no values in a store.");

        /// <summary>A value that is an object in the form FerroUI has it. <paramref name="holder"/> keeps it, unless it is a child.</summary>
        internal FerroObjectForm FormOf(AvaloniaObject holder, object? value) => IsElement ? new((ulong)((value as AvaloniaObject)?.NativeAddress ?? 0), 0) : holder.KeepValue(value);

        /// <summary>Writes a value for FerroUI, which is to have it apart from an object, and gives its kind. <paramref name="holder"/> keeps what is an object.</summary>
        internal virtual uint WriteGiven(AvaloniaObject holder, object? value, void* room)
        {
            *(FerroObjectForm*)room = holder.KeepValue(value);
            return FerroSlots.Object;
        }

        /// <summary>What selectors watch in place of a property .NET keeps: a number that another value moves. One with another owner is the same property.</summary>
        internal void* Watched => IsDirect && !IsThere && (OfNumber(Id)._isWatched = true) ? FerroImports.DirectProperty(Name, Id) : Slot.Address;
        private bool _isWatched;

        internal void TellSelectors(nint target)
        {
            if (target != 0 && OfNumber(Id)._isWatched) FerroNative.Check(FerroImports.DirectChanged((void*)target, Id));
        }

        // ---- Metadata and defaults ---------------------------------------------------------------------------------------

        /// <summary>The properties a class of an application gives another default: FerroUI has the one of its own class.</summary>
        private protected static readonly ConcurrentDictionary<Type, ConcurrentBag<AvaloniaProperty>> s_defaults = new();

        /// <summary>A class got metadata, in place of <paramref name="before"/>.</summary>
        private void Overridden(Type type, AvaloniaPropertyMetadata before)
        {
            if (IsDirect) return;
            // The one default of a property that no class has another one of is still there now: the metadata of the class says what it is.
            if (!OwnAssemblies.Contains(type) && !Equals(((IStyledPropertyMetadata)GetMetadata(type)).DefaultValue, ((IStyledPropertyMetadata)before).DefaultValue)) s_defaults.GetOrAdd(type, static _ => new()).Add(this);
            if (_place.Slot.Address != null) TellClass(type);
        }

        /// <summary>Gives a new element the defaults of its class of .NET that FerroUI has not for the class: those of a property beside one of .NET, and members of enumerations.</summary>
        internal static void SendDefaults(AvaloniaObject element, Type type)
        {
            if (s_defaults.IsEmpty || OwnAssemblies.Contains(type)) return;
            SendDefaults(element, type.BaseType!);
            if (!s_defaults.TryGetValue(type, out var properties)) return;
            foreach (var property in properties)
                if ((property.Slot.Kind is 0 or 1 || property.NeedsSync) && !element.IsSet(property)) element.SyncPropertyToFerro(property, null, property.GetDefaultValueUntyped(type));
        }

        internal object? GetDefaultValueUntyped(Type type) => this is IStyledPropertyAccessor styled ? styled.GetDefaultValue(type) : ((IDirectPropertyAccessor)this).GetUnsetValue(type);

        // ---- Who hears the changes ---------------------------------------------------------------------------------------

        /// <summary>Who hears the changes, for each class of objects by its number, and what .NET may write itself: FerroUI goes by it too.</summary>
        private Answers* _answers;
        /// <summary>Somebody listens to the changes on all objects.</summary>
        private volatile bool _isHeard;

        /// <summary>Whether somebody in .NET hears the change, whichever object it is of.</summary>
        internal static bool IsTold(long answer) => (answer & 1L << 35) != 0;

        /// <summary>Whether anything observes the changes of this property on every object.</summary>
        internal abstract bool HasChangedObservers { get; }
        /// <summary>Somebody asked once for where all elements are: a new element looks only then whether he still listens.</summary>
        internal static bool IsPlaceHeard { get; private set; }
        /// <summary>What FerroUI has to know for an answer (<see cref="FerroImports.Quiet"/>).</summary>
        private protected virtual uint About => 0;

        /// <summary>Somebody who asks for the changes of the property on all objects listens to them, as far as this property knows. From any thread:
        /// that of the interface may find the answers at the same time, and looks at the mark after it.</summary>
        private protected void Heard()
        {
            if (_isHeard) return;
            _isHeard = true;
            IsPlaceHeard |= Name is "Parent" or "TemplatedParent" or "VisualParent" or "Bounds";
            Interlocked.MemoryBarrier();
            var answers = _answers != null ? _answers : _place.Slot.Answers;
            if (answers != null) FerroImports.Heard(answers);
            // FerroUI tells one that was added to another class under the number of the first.
            if (IsDirect) OfNumber(Id).Heard();
        }

        /// <summary>What a change has an effect on, where .NET may write the value itself; negative where FerroUI has to hear it at once.</summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal long AnswerFor(AvaloniaObject target, int type)
        {
            var answers = _answers;
            return answers != null && (uint)type < answers->Count && answers->Version == FerroChanges.Version && answers->All[type] is not 0 and var answer ? answer : Ask(target);
        }

        private long Ask(AvaloniaObject target)
        {
            if (_answers == null)
            {
                _answers = IsDirect && !IsThere ? FerroImports.Answers() : Slot.Answers;
                Interlocked.MemoryBarrier();
                if (_isHeard) FerroImports.Heard(_answers);
            }
            return FerroImports.Quiet((void*)target.NativeAddress, IsDirect ? null : _place.Slot.Address, _answers, _place.Slot.Kind, About | (NeedsSync && _place.Paired == 0 || IsHeardBy(target) ? 1u : 0));
        }

        /// <summary>Whether the class of an object reacts to a change itself: one of an application does when it overrides the member for that.</summary>
        private bool IsHeardBy(AvaloniaObject target)
        {
            if (target.HearsInApplication || target.OverridesMemberFor(this)) return true;
            for (var type = target.GetType(); type != null && type != typeof(AvaloniaObject); type = type.BaseType)
                if (OwnAssemblies.Contains(type))
                {
                    if (FerroHearsOfAttribute.Hears(type, Name)) return true;
                    foreach (var own in type.GetCustomAttributes(typeof(FerroHearsAttribute), false))
                        if (((FerroHearsAttribute)own).Hears(Name)) return true;
                }
            return false;
        }
    }

    public abstract partial class AvaloniaProperty<TValue>
    {
        internal override bool HasChangedObservers => _changed.HasObservers;
    }

    public unsafe partial class StyledProperty<TValue>
    {
        /// <summary>Whether a value is an object to FerroUI, which has its place: what has no form both sides know.</summary>
        internal static bool HasObjects
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => ValueKind<TValue>.Of == FerroSlots.Object;
        }

        /// <summary>The bytes of a value in a slot, for one that is no object: an enumeration and a number of another size are one in 64 bits.</summary>
        internal static int SlotSize
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => ValueKind<TValue>.Of == ValueKind<TValue>.Number ? sizeof(long) : Unsafe.SizeOf<TValue>();
        }

        /// <summary>Writes a value that is no object in the form FerroUI keeps it.</summary>
        internal static void ToSlot(TValue value, void* room)
        {
            if (ValueKind<TValue>.Of != ValueKind<TValue>.Number) Unsafe.WriteUnaligned(room, value);
            else *(long*)room = Unsafe.SizeOf<TValue>() switch { 1 => Unsafe.As<TValue, byte>(ref value), 2 when typeof(TValue) == typeof(ushort) => Unsafe.As<TValue, ushort>(ref value), 2 => Unsafe.As<TValue, short>(ref value), 4 when typeof(TValue) == typeof(uint) => Unsafe.As<TValue, uint>(ref value), 4 => Unsafe.As<TValue, int>(ref value), _ => Unsafe.As<TValue, long>(ref value) };
        }

        /// <summary>Writes a value in the form FerroUI keeps it: <paramref name="holder"/> keeps what is an object.</summary>
        internal void ToForm(AvaloniaObject holder, TValue value, void* room)
        {
            if (HasObjects) *(FerroObjectForm*)room = FormOf(holder, value);
            else ToSlot(value, room);
        }

        // The classes name each object they react to but inherited ones; a child has an owner to tell in any case.
        private protected override uint About => (ValidateValue is not null ? 2u : 0) | (HasObjects && (IsElement || Inherits) && _place.Own == null ? 4u : 0);

        private protected override uint KindOf(void* room)
        {
            if (!HasObjects) ToSlot(GetDefaultValue(OwnerType), room);
            return ValueKind<TValue>.Of;
        }

        private protected override void TellClass(Type type)
        {
            var known = (void*)FerroClasses.Of(type);
            if (known == null) return;
            var metadata = GetMetadata(type);
            if (metadata.CoerceValue is not null) FerroImports.PropertyCoerce(_place.Slot.Address, known, _place.Slot.Kind, Id);
            if (HasObjects || _place.Slot.Kind == 1 || !s_defaults.TryGetValue(type, out var others) || !others.Contains(this)) return;
            ulong* room = stackalloc ulong[4];
            ToSlot(metadata.DefaultValue, room);
            FerroImports.PropertyDefault(_place.Slot.Address, known, _place.Slot.Kind, room);
        }

        internal override void ValueChanged(AvaloniaObject target, BindingPriority priority, int flags, nint values)
        {
            var (old, value) = ((flags & 2) != 0 ? target.FromForm(this, (void*)values) : GetDefaultValue(target), target.FromForm(this, (void*)(values + 32)));
            // It may be no other value, which the object has from a stronger giver now.
            if ((flags & 8) != 0 && NeedsSync && EqualityComparer<TValue>.Default.Equals(old, value)) target.SyncPropertyToFerro(this, old, value);
            else target.ValueChanged(this, old, value, priority, (flags & 1) != 0, (flags & 4) != 0 || HasObjects && NeedsSync && target.IsInFerro((void*)(values + 32)));
        }

        /// <summary>What .NET makes of a value FerroUI is about to take: whether it is another one.</summary>
        internal override bool Coerce(AvaloniaObject target, nint value)
        {
            var given = target.FromForm(this, (void*)value);
            var coerced = CoerceValue(target, given);
            if (EqualityComparer<TValue>.Default.Equals(given, coerced)) return false;
            ToForm(target, coerced, (void*)value);
            return true;
        }

        /// <summary>Gives an object the value of a binding as its local one.</summary>
        internal override void RouteSetDirectValueUnchecked(AvaloniaObject target, PropertyStore.IValueEntry entry)
            => target.GetValueStore().SetLocalValue(this, PropertyStore.IValueEntry.TryGetValue<TValue>(entry, out var value) ? Allowed(target, value) : GetDefaultValue(target));

        internal override void Follow(AvaloniaObject target, BindingExpressionBase expression, BindingPriority priority, long number, Followed* answer) => target.Follow(this, expression, priority, number, answer);

        internal override uint WriteGiven(AvaloniaObject holder, object? value, void* room)
        {
            var taken = TryConvert(value);
            if (taken.HasError) throw taken.Error!;
            var typed = (TValue)taken.Value!;
            if (ValidateValue?.Invoke(typed) == false) throw new ArgumentException($"{value} is not a valid value for '{Name}.");
            ToForm(holder, typed, room);
            return Slot.Kind;
        }

        /// <summary>What the property has of a value of a binding: its default where it does not take the value.</summary>
        internal TValue Allowed(AvaloniaObject owner, TValue value) => ValidateValue is not { } validate || validate(value) ? value : GetDefaultValue(owner);

        /// <summary>What a change is told with to those who do not keep it.</summary>
        private AvaloniaPropertyChangedEventArgs<TValue>? _args;
        internal AvaloniaPropertyChangedEventArgs<TValue>? TakeArgs() => Interlocked.Exchange(ref _args, null);
        internal void GiveArgs(AvaloniaPropertyChangedEventArgs<TValue> args) => _args = args;
    }
}
