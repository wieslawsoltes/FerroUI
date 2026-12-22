#nullable enable
using System.Collections.Concurrent;

namespace Avalonia
{
    /// <summary>The assemblies of this package: what they declare is a member of FerroUI.</summary>
    internal static class OwnAssemblies
    {
        private static readonly HashSet<string> s_names = new(StringComparer.Ordinal)
        {
            "Avalonia.Base", "Avalonia.Controls", "Avalonia.Controls.ColorPicker", "Avalonia.Dialogs", "Avalonia.Markup", "Avalonia.Markup.Xaml",
            "Avalonia.Themes.Fluent", "Avalonia.Themes.Simple", "Avalonia.Desktop", "Avalonia.Headless",
        };

        private static readonly ConcurrentDictionary<System.Reflection.Assembly, bool> s_known = new();
        private static readonly HashSet<Type> s_linked = new();

        /// <summary>Takes the classes of an assembly that are the source of Avalonia: they do in .NET what they do, as those of an application.</summary>
        public static void Linked(Type[] types) => s_linked.UnionWith(types);

        public static bool Contains(Type type) => !s_linked.Contains(type) && s_known.GetOrAdd(type.Assembly, static a => s_names.Contains(a.GetName().Name ?? string.Empty));
    }

    /// <summary>What FerroUI has for a property. The original has the rest (<c>originals.json</c>): what a property is, and its metadata.</summary>
    public abstract unsafe partial class AvaloniaProperty
    {
        // ---- The property of FerroUI -------------------------------------------------------------------------------------

        private long _ferroId = -1;
        private protected FerroSlotProperty _slot;
        /// <summary>Every property of .NET that has a number, at that number.</summary>
        internal static AvaloniaProperty?[] Numbered { get; private set; } = new AvaloniaProperty?[1024];

        /// <summary>The number of the property of FerroUI of this name, 0 for none. That one an application or a library registers has the name of
        /// one means nothing.</summary>
        internal long FerroPropertyId => _ferroId >= 0 ? _ferroId : FindFerroId();
        internal FerroPropKind FerroKind { get; private set; }

        private long FindFerroId()
        {
            if (!OwnAssemblies.Contains(OwnerType) || !FerroIds.PropertyByName.TryGetValue($"{OwnerType.Name}.{Name}", out var known) && !FerroIds.PropertyByName.TryGetValue(Name, out known)) return _ferroId = 0;
            FerroKind = known.Kind;
            return _ferroId = known.Id;
        }

        /// <summary>FerroUI is not given this property: what it is about, only .NET knows.</summary>
        internal void KeepManaged() => _ferroId = 0;

        /// <summary>The property of FerroUI that has the values: the one of the same name where its values have a form both sides know, else one
        /// of its own.</summary>
        internal ref readonly FerroSlotProperty Slot
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get
            {
                if (_slot.Address == null) FindSlot();
                return ref _slot;
            }
        }

        /// <summary>FerroUI has another property of this name, which gets each value too.</summary>
        internal bool NeedsSync { get; private set; }

        /// <summary>Whether FerroUI has a property beside this one, with a slot in its store.</summary>
        private bool IsInStore => Slot.Address != null && NeedsSync;
        /// <summary>The property of FerroUI beside this one, and what it takes of an object in one write with it (<c>ferro_avalonia_counterpart_kind</c>).</summary>
        internal void* Own { get; private set; }
        internal int OwnKind { get; private set; }
        internal uint OwnId { get; private set; }
        /// <summary>FerroUI knows that the two are one: what gives one a value gives it to both, and .NET need not be told.</summary>
        private bool _isPaired;
        /// <summary>The value is an element FerroUI has as the value of its property, too: there is no other one to keep in step.</summary>
        internal bool IsElement { get; private set; }

        private protected bool _isThere;
        /// <summary>Whether FerroUI has the value of this direct property, and tells its changes.</summary>
        internal bool IsThere => _isThere && (_slot.Address != null || FindDirect());

        internal static AvaloniaProperty OfNumber(int number) => Numbered[number]!;

        private int _number;
        /// <summary>The number of this object: the <c>Id</c>, or another one where a property with another owner has that.</summary>
        internal int Number => _number != 0 ? _number : TakeNumber();

        private int TakeNumber()
        {
            lock (s_ownDefaults)
            {
                if (_number != 0) return _number;
                int number = Id < Numbered.Length && Numbered[Id] != null ? System.Threading.Interlocked.Increment(ref s_nextId) : Id;
                if (number >= Numbered.Length) Numbered = [.. Numbered, .. new AvaloniaProperty?[number]];
                Numbered[number] = this;
                return _number = number;
            }
        }

        private bool FindDirect()
        {
            TakeNumber();
            // One added to another class is the same property, for which FerroUI may have one of its own there.
            var first = OfNumber(Id);
            bool isAdded = first != this && first.IsThere;
            FerroSlotProperty slot = default;
            FerroImports.SlotProperty(OwnerType.Name, Name, true, &slot);
            _slot = slot;
            if (isAdded && _slot.Address != null) _slot.Answers = first._slot.Answers;
            else if (isAdded) _slot = first._slot;
            if (_slot.Address == null) return _isThere = false;
            FerroImports.StoreName(_slot.Address, Id, _slot.Answers);
            if (_isHeard) FerroImports.Heard(_slot.Answers);
            return true;
        }

        private void FindSlot()
        {
            if (IsDirect) throw new InvalidOperationException($"{OwnerType.Name}.{Name} is a direct property: its object has the value.");
            FerroNative.EnsureLoaded();
            FerroSlotProperty slot = default;
            if (FerroPropertyId > 0) FerroImports.SlotProperty(OwnerType.Name, Name, false, &slot);
            if (slot.Kind == 0 || !IsSlotKind(slot.Kind))
            {
                var (own, id) = ((nint)slot.Address, slot.Id);
                slot = RegisterSlot();
                NeedsSync = FerroPropertyId > 0;
                if (own != 0 && NeedsSync && slot.Kind == FerroSlots.Object)
                {
                    // What may be an element is none FerroUI keeps for a style.
                    _isPaired = Inherits || PropertyType != typeof(object) && !typeof(Visual).IsAssignableFrom(PropertyType);
                    Own = (void*)own;
                    OwnId = id;
                    FerroImports.StorePair(slot.Address, Own, _isPaired);
                    OwnKind = FerroImports.CounterpartKind(Own);
                }
            }
            if (slot.Address == null) throw new InvalidOperationException($"FerroUI has no place for the values of {OwnerType.Name}.{Name}.");
            _slot = slot;
            IsElement = slot.Kind == ValueKind<object>.Element;
            FerroImports.StoreName(slot.Address, Number, slot.Answers);
            foreach (var type in _metadata.Keys) TellClass(type);
            foreach (var (type, effects) in _effects ?? []) FerroImports.PropertyAffects(slot.Address, (void*)FerroClasses.Of(type), effects);
        }

        private List<(Type Type, int Effects)>? _effects;

        /// <summary>Has FerroUI make the measure (1), the arrangement (2) or the drawing (4) of the objects of a class invalid when they have another
        /// value of one of these properties. The values of a direct property are of .NET.</summary>
        internal static void Affects<T>(AvaloniaProperty[] properties, int effects) where T : Visual
        {
            foreach (var property in properties)
            {
                if (property.IsDirect) property.Changed.Subscribe(new Reactive.AnonymousObserver<AvaloniaPropertyChangedEventArgs>(e => { if (e.Sender is T element) FerroNative.Invalidate(element.FerroHandle, effects & 3); }));
                else (property._effects ??= []).Add((typeof(T), effects));
                if (property._slot.Address != null && !property.IsDirect) FerroImports.PropertyAffects(property._slot.Address, (void*)FerroClasses.Of(typeof(T)), effects);
            }
        }

        private protected virtual FerroSlotProperty RegisterSlot() => default;
        /// <summary>Whether the values have the form in memory the kind stands for.</summary>
        private protected virtual bool IsSlotKind(uint kind) => false;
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
        private void* _watched;
        private static int s_changes;

        internal void* Watched
        {
            get
            {
                if (!IsDirect || IsThere) return Slot.Address;
                int none = 0;
                FerroSlotProperty watched;
                var first = Number == Id ? this : OfNumber(Id);
                if (first._watched == null && FerroImports.Property(Name, null, ValueKind<int>.Of, &none, 0, &watched)) first._watched = watched.Address;
                return first._watched;
            }
        }

        internal void TellSelectors(nint target)
        {
            if (target == 0 || Id >= Numbered.Length || Numbered[Id] is not { } first || first._watched == null) return;
            int change = ++s_changes;
            FerroNative.Check(FerroImports.SlotWrite((void*)target, first._watched, ValueKind<int>.Of, &change, false));
        }

        // ---- Metadata and defaults ---------------------------------------------------------------------------------------

        private static readonly ConcurrentDictionary<System.Reflection.Assembly, (HashSet<string> Properties, Func<string, string, object?> Find)> s_ownDefaults = new();

        /// <summary>The classes of this package that give the properties of <paramref name="assembly"/> another default;
        /// <paramref name="find"/> takes a property and a class.</summary>
        internal static void AddOwnDefaults(System.Reflection.Assembly assembly, string[] properties, Func<string, string, object?> find)
            => s_ownDefaults[assembly] = (new HashSet<string>(properties, StringComparer.Ordinal), find);

        private protected bool HasOwnDefaults => s_ownDefaults.TryGetValue(OwnerType.Assembly, out var own) && own.Properties.Contains($"{OwnerType.FullName}.{Name}");

        /// <summary>The metadata of a class itself: what it was given, or the default a class of this package has.</summary>
        private bool FindMetadata(Type type, [System.Diagnostics.CodeAnalysis.NotNullWhen(true)] out AvaloniaPropertyMetadata? metadata)
        {
            if (_metadata.TryGetValue(type, out metadata)) return true;
            if (!s_ownDefaults.TryGetValue(OwnerType.Assembly, out var own) || !OwnAssemblies.Contains(type) || own.Find($"{OwnerType.FullName}.{Name}", type.FullName!) is var value && value == UnsetValue) return false;
            metadata = MetadataOf(value);
            metadata.Merge(GetMetadata(type.BaseType!), this);
            metadata.Freeze();
            return true;
        }

        private protected virtual AvaloniaPropertyMetadata MetadataOf(object? defaultValue) => throw new NotSupportedException();

        /// <summary>The properties a class of an application gives another default: FerroUI has the one of its own class.</summary>
        private protected static readonly ConcurrentDictionary<Type, ConcurrentBag<AvaloniaProperty>> s_defaults = new();

        /// <summary>A class got metadata, in place of <paramref name="before"/>.</summary>
        private void Overridden(Type type, AvaloniaPropertyMetadata before)
        {
            if (IsDirect) return;
            if (!OwnAssemblies.Contains(type) && !Equals(GetDefaultValueUntyped(type), ((IStyledPropertyMetadata)before).DefaultValue)) s_defaults.GetOrAdd(type, static _ => new()).Add(this);
            if (_slot.Address != null) TellClass(type);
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
        /// <summary>What FerroUI has to know for an answer (<see cref="FerroImports.Quiet"/>).</summary>
        private protected virtual uint About => 0;

        /// <summary>Somebody who asks for the changes of the property on all objects listens to them, as far as this property knows. From any thread:
        /// that of the interface may find the answers at the same time, and looks at the mark after it.</summary>
        private protected void Heard()
        {
            if (_isHeard) return;
            _isHeard = true;
            Interlocked.MemoryBarrier();
            var answers = _answers != null ? _answers : _slot.Answers;
            if (answers != null) FerroImports.Heard(answers);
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
            return FerroImports.Quiet((void*)target.NativeAddress, IsDirect ? null : _slot.Address, _answers, _slot.Kind, About | (NeedsSync && !_isPaired || IsHeardBy(target) ? 1u : 0));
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

        /// <summary>The bytes of a value in a slot, for one that is no object: an enumeration is a number in 64 bits.</summary>
        internal static int SlotSize
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => ValueKind<TValue>.Of == ValueKind<TValue>.Number ? sizeof(long) : Unsafe.SizeOf<TValue>();
        }

        /// <summary>Writes a value that is no object in the form FerroUI keeps it.</summary>
        internal static void ToSlot(TValue value, void* room)
        {
            if (ValueKind<TValue>.Of != ValueKind<TValue>.Number) Unsafe.WriteUnaligned(room, value);
            else *(long*)room = Unsafe.SizeOf<TValue>() switch { 1 => Unsafe.As<TValue, byte>(ref value), 2 => Unsafe.As<TValue, short>(ref value), 4 => Unsafe.As<TValue, int>(ref value), _ => Unsafe.As<TValue, long>(ref value) };
        }

        /// <summary>Writes a value in the form FerroUI keeps it: <paramref name="holder"/> keeps what is an object.</summary>
        internal void ToForm(AvaloniaObject holder, TValue value, void* room)
        {
            if (HasObjects) *(FerroObjectForm*)room = FormOf(holder, value);
            else ToSlot(value, room);
        }

        // The classes name each object they react to but inherited ones; a child has an owner to tell in any case.
        private protected override uint About => (ValidateValue is not null ? 2u : 0) | (HasObjects && (IsElement || Inherits) && Own == null ? 4u : 0);

        // .NET keeps the elements of these as children. Another property with an element would have to keep it alive.
        private protected override bool IsSlotKind(uint kind) => kind == ValueKind<TValue>.Of || kind is 1 or >= ValueKind<TValue>.Flags && typeof(TValue).IsEnum && FerroEnums.AreSame(typeof(TValue).FullName!)
            || kind == ValueKind<TValue>.Element && Name == "Child" && OwnerType.Name is "Decorator" or "Popup";

        private protected override FerroSlotProperty RegisterSlot()
        {
            ulong* room = stackalloc ulong[4];
            *room = 0;
            // FerroUI knows no default that is an object: .NET has it.
            if (!HasObjects) ToSlot(GetDefaultValue(OwnerType), room);
            // The one beside a property of FerroUI has a name of its own: handlers of FerroUI go by the name, too.
            bool isBeside = FerroPropertyId > 0;
            uint flags = (Inherits ? 1u : 0) | (OwnerType == typeof(StyledElement) && Name == nameof(StyledElement.DataContext) ? 2u : 0);
            FerroSlotProperty slot;
            return FerroImports.Property((isBeside ? $"{OwnerType.FullName}:{Name}" : Name).Replace('.', ':'), isBeside ? null : (void*)FerroClasses.Of(OwnerType), ValueKind<TValue>.Of, room, flags, &slot) ? slot : default;
        }

        private protected override void TellClass(Type type)
        {
            var known = (void*)FerroClasses.Of(type);
            if (known == null) return;
            var metadata = GetMetadata(type);
            if (metadata.CoerceValue is not null) FerroImports.PropertyCoerce(_slot.Address, known, _slot.Kind, Id);
            if (HasObjects || _slot.Kind == 1 || !s_defaults.TryGetValue(type, out var others) || !others.Contains(this)) return;
            ulong* room = stackalloc ulong[4];
            ToSlot(metadata.DefaultValue, room);
            FerroImports.PropertyDefault(_slot.Address, known, _slot.Kind, room);
        }

        private protected override AvaloniaPropertyMetadata MetadataOf(object? defaultValue) => new StyledPropertyMetadata<TValue>(new Optional<TValue>((TValue)defaultValue!));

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
