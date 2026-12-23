#nullable enable
using System.Collections.Concurrent;
using System.Diagnostics.CodeAnalysis;

namespace Avalonia
{
    /// <summary>The assemblies of this package: what they declare is a member of FerroUI.</summary>
    internal static class OwnAssemblies
    {
        private static readonly ConcurrentDictionary<Type, Type?> s_known = new();
        private static readonly HashSet<string> s_linked = new(StringComparer.Ordinal);

        /// <summary>Takes the names of the classes of an assembly that are the source of Avalonia: they do in .NET what they do, as those of an application.</summary>
        public static void Linked(string[] types)
        {
            s_linked.UnionWith(types);
            s_known.Clear();
        }

        public static bool Contains(Type type) => s_known.GetOrAdd(type, static type => !s_linked.Contains(type.FullName ?? "") && type.Assembly.GetName().Name
            is "Avalonia.Base" or "Avalonia.Controls" or "Avalonia.Controls.ColorPicker" or "Avalonia.Dialogs" or "Avalonia.Markup" or "Avalonia.Markup.Xaml"
            or "Avalonia.Themes.Fluent" or "Avalonia.Themes.Simple" or "Avalonia.Desktop" or "Avalonia.Headless" or "Avalonia.OpenGL" ? type : null) is not null;
    }

    /// <summary>What FerroUI has for a property. The original has the rest (<c>originals.json</c>): what a property is, and its metadata.</summary>
    public abstract unsafe partial class AvaloniaProperty
    {
        // ---- The property of FerroUI -------------------------------------------------------------------------------------

        private long _ferroId = -1;
        private protected PropertyPlace _place;
        /// <summary>Every property of .NET that has a number, at that number.</summary>
        internal static AvaloniaProperty?[] Numbered { get; private set; } = new AvaloniaProperty?[1024];

        /// <summary>The number of the property FerroUI has of this name for the class, 0 for none. That one an application or a library registers has the name of one
        /// means nothing.</summary>
        internal long FerroPropertyId => _ferroId >= 0 ? _ferroId : _ferroId = _says != 0 || OwnAssemblies.Contains(OwnerType) ? FerroImports.PropertyNumber(OwnerType.Name, Name) : 0;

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
        internal ref readonly PropertyPlace Place => ref _place;
        /// <summary>The value is an element FerroUI has as the value of its property, too: there is no other one to keep in step.</summary>
        internal bool IsElement => _place.Slot.Kind == ValueKind<object>.Element;

        private protected bool _isThere;
        /// <summary>Whether FerroUI has the value of this direct property, and tells its changes.</summary>
        internal bool IsThere => _isThere && (_place.Slot.Address != null || FindPlace());

        internal static AvaloniaProperty OfNumber(int number) => Numbered[number]!;

        /// <summary>The number of this object: the <c>Id</c>, but for a property with another owner, which has that of the first one.</summary>
        internal int Number { get; private set; }

        private int TakeNumber()
        {
            lock (s_defaults)
            {
                if (++s_nextId == Numbered.Length) Numbered = [.. Numbered, .. new AvaloniaProperty?[s_nextId]];
                Numbered[s_nextId] = this;
                return s_nextId;
            }
        }

        private static readonly ConcurrentDictionary<Type, object> s_heard = new();
        /// <summary>Has FerroUI know all properties of a class whose objects hear each of them, as it tells only those it knows. Once for each class.</summary>
        internal static void FindAll(Type type)
        {
            if (!s_heard.TryAdd(type, type)) return;
            foreach (var property in (AvaloniaProperty[])[.. AvaloniaPropertyRegistry.Instance.GetRegistered(type), .. AvaloniaPropertyRegistry.Instance.GetRegisteredAttached(type)])
                _ = property.IsDirect ? property.IsThere : property.Slot.Address != null;
        }

        /// <summary>Has FerroUI give the property its place, in one call: false for a direct one FerroUI has no values for.</summary>
        private bool FindPlace()
        {
            if (IsDirect && !_isThere) throw new InvalidOperationException($"{OwnerType.Name}.{Name} is a direct property: its object has the value.");
            FerroNative.EnsureLoaded();
            ulong* room = stackalloc ulong[4] { 0, 0, 0, 0 };
            // What this package declares says it; a program the library is linked into has to say which types of values it has.
            bool isKnown = FerroPropertyId > 0, isSaid = _says != 0 && !FerroNative.IsLinked;
            uint kind = isSaid ? _says & 0xFF : KindOf(room), flags = (_says != 0 ? _says >> 8 & 0xFF : (Inherits ? 1u : 0) | (IsDirect ? 4u : 0) | (PropertyType.IsEnum && FerroEnums.AreSame(PropertyType.FullName!) ? 16u : 0)
                // What may be an element is none FerroUI keeps for a style.
                | (Inherits || PropertyType != typeof(object) && !typeof(Visual).IsAssignableFrom(PropertyType) ? 32u : 0)) | (isKnown ? 8u : 0);
            // One added to another class is the same property, for which FerroUI may have one of its own there.
            var first = IsDirect && OfNumber(Id) is var known && known != this && known.IsThere ? known._place.Slot : default;
            var form = new PropertyForm { Class = isKnown || IsDirect ? null : (void*)FerroClasses.Of(OwnerType), Default = isSaid && _default != null && kind != FerroSlots.Object ? null : room, First = first.Address != null ? &first : null, Kind = kind, Flags = flags, Number = IsDirect ? Id : Number };
            fixed (PropertyPlace* place = &_place)
                while (!FerroImports.Property(OwnerType.FullName, Name, &form, place))
                {
                    if (IsDirect) return _isThere = false;
                    if (form.Default != null) throw new InvalidOperationException($"FerroUI has no place for the values of {OwnerType.Name}.{Name}.");
                    // One FerroUI has not, or in another form: it takes the default from here.
                    form.Kind = KindOf(room);
                    form.Default = room;
                }
            if (IsDirect && _isHeard) FerroImports.Heard(_place.Slot.Answers);
            if (_known != null) foreach (var type in _metadata.Keys) TellClass(type);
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

        // ---- What this package declares ----------------------------------------------------------------------------------

        /// <summary>What a property of this package is, in the numbers the generator writes (<c>DeclaredProperties.cs</c>): the kind of its values, what FerroUI has to
        /// know (<see cref="PropertyForm.Flags"/>), and from the 16th bit on the binding mode, then a bit each for one that validates data, is attached, has its
        /// values in FerroUI though it is direct, and for metadata without a default. 0 for a property somebody else registered.</summary>
        private uint _says;
        private const uint ValidatesData = 1 << 19, Attached = 1 << 20, There = 1 << 21, NoDefault = 1 << 22;
        private protected object? _default;
        /// <summary>What a property calls: the check of its values, or its getter and its setter.</summary>
        private protected Delegate? _first, _second;

        /// <summary>What a class of this package has for a property of another one.</summary>
        private sealed class Row(Type of, object? value, uint says, Row? before)
        {
            public readonly Type Of = of;
            public readonly object? Default = value;
            public readonly uint Says = says;
            public readonly Row? Before = before;
        }

        private Row? _rows;

        /// <summary>A property of this package. It is made without a constructor, and gets its metadata when somebody asks for it: a program would compile more than
        /// ten methods for each type of values at its start, and make three objects for each property, for what few properties are asked.</summary>
        [DynamicDependency("#ctor", typeof(StyledProperty<>)), DynamicDependency("#ctor", typeof(AttachedProperty<>)), DynamicDependency("#ctor", typeof(DirectProperty<,>))]
        [UnconditionalSuppressMessage("Trimming", "IL2067", Justification = "The constructors are kept, and what they do is done here.")]
        internal static AvaloniaProperty Own(Type type, Type owner, string name, uint says, object? value = null, Delegate? first = null, Delegate? second = null)
        {
            var made = (AvaloniaProperty)RuntimeHelpers.GetUninitializedObject(type);
            made.Name = name;
            made.OwnerType = owner;
            made._ferroId = -1;
            made._says = says;
            made._default = value;
            made._first = first;
            made._second = second;
            made.Inherits = (says & 1 << 8) != 0;
            made.IsDirect = (says & 4 << 8) != 0;
            made.IsAttached = (says & Attached) != 0;
            made.IsReadOnly = made.IsDirect && second is null;
            made._isThere = (says & There) != 0;
            made.Id = made.Number = made.TakeNumber();
            AvaloniaPropertyRegistry.Instance.Register(owner, made);
            if (made.IsAttached) AvaloniaPropertyRegistry.Instance.RegisterAttached(typeof(AvaloniaObject), made);
            return made;
        }

        /// <summary>Another class of this package has the property, too, with metadata of its own where <paramref name="says"/> is not 0.</summary>
        internal AvaloniaProperty OwnedBy(Type type, uint says = 0, object? value = null)
        {
            if (says != 0) HasIn(type, says, value);
            AvaloniaPropertyRegistry.Instance.Register(type, this);
            return this;
        }

        /// <summary>A class of this package has metadata of its own for the property.</summary>
        internal void HasIn(Type type, uint says, object? value)
        {
            lock (s_defaults)
                if (_known is null)
                {
                    _rows = new(type, value, says, _rows);
                    if (_isTaken) ForgetDefault();
                    return;
                }
            MetadataOf(value, says, type);
        }

        /// <summary>The metadata a constructor makes, for the first who asks.</summary>
        private AvaloniaPropertyMetadata MakeMetadata()
        {
            lock (s_defaults)
            {
                if (_known is { } known) return known;
                var all = new Dictionary<Type, AvaloniaPropertyMetadata>(ReferenceEqualityComparer.Instance);
                var first = all[IsAttached ? typeof(AvaloniaObject) : OwnerType] = MetadataOf(_default, _says, null);
                first.Freeze();
                Add(_rows);
                (_metadata, _singleHostType, _singleMetadata) = (all, OwnerType, _rows is null ? first : null);
                Volatile.Write(ref _known, first);
                return first;

                void Add(Row? row)
                {
                    if (row is null) return;
                    Add(row.Before);
                    AvaloniaPropertyMetadata? above = null;
                    for (var at = row.Of; at != null && !all.TryGetValue(at, out above); at = at.BaseType) { }
                    var made = MetadataOf(row.Default, row.Says, null);
                    made.Merge(above ?? first, this);
                    made.Freeze();
                    all[row.Of] = made;
                }
            }
        }

        /// <summary>Metadata of the type of the values, which a class gets where there is a <paramref name="type"/>.</summary>
        private protected abstract AvaloniaPropertyMetadata MetadataOf(object? value, uint says, Type? type);
        private protected static (BindingMode Mode, bool Validates, bool HasDefault) Said(uint says) => ((BindingMode)(says >> 16 & 7), (says & ValidatesData) != 0, (says & NoDefault) == 0);
        private protected static T Value<T>(object? value) => value is T given ? given : default!;

        /// <summary>Whether every class has the default this package declares, which then takes no metadata.</summary>
        private protected bool HasOneDefault => _says != 0 && _rows is null && (_known is null || _singleMetadata is not null);
        private protected bool _isTaken;
        private protected virtual void ForgetDefault() { }
        private protected abstract Type ValueType { get; }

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
            {
                if (property.Slot.Kind is not (0 or 1) && !property.NeedsSync || element.IsSet(property)) continue;
                var value = property.GetDefaultValueUntyped(type);
                if (property.NeedsSync) element.SyncPropertyToFerro(property, null, value);
                // It has this one until somebody gives it another, a style too: a local value would hide that of a style.
                else property.RouteSetCurrentValue(element, value);
            }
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
        /// <summary>What somebody hears of all elements: where they are. Few ask for it, and they go on for as long as the program.</summary>
        internal static FerroHooks HeardOfAll { get; private set; }
        /// <summary>What FerroUI has to know for an answer (<see cref="FerroImports.Quiet"/>). The classes name each object they react to but inherited ones; a child
        /// has an owner to tell in any case.</summary>
        private uint About => IsDirect ? 0 : (_first is not null ? 2u : 0) | (_place.Slot.Kind is FerroSlots.Object or ValueKind<object>.Element && (IsElement || Inherits) && _place.Own == null ? 4u : 0);

        /// <summary>Somebody who asks for the changes of the property on all objects listens to them, as far as this property knows. From any thread:
        /// that of the interface may find the answers at the same time, and looks at the mark after it.</summary>
        private protected void Heard()
        {
            if (_isHeard) return;
            _isHeard = true;
            HeardOfAll |= Name switch { "Bounds" => FerroHooks.Bounds, "Parent" or "TemplatedParent" or "VisualParent" => FerroHooks.Places, _ => 0 };
            Interlocked.MemoryBarrier();
            var answers = _answers != null ? _answers : _place.Slot.Answers;
            if (answers != null) FerroImports.Heard(answers);
            // FerroUI tells one that was added to another class under the number of the first.
            if (IsDirect) OfNumber(Id).Heard();
        }

        /// <summary>What a change has an effect on, where .NET may write the value itself; negative where FerroUI has to hear it at once.</summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal long AnswerFor(AvaloniaObject target, uint type) => FerroAnswers.Of(_answers, type) is not 0 and var answer ? answer : Ask(target);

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
        internal bool IsHeardBy(AvaloniaObject target) => target.HearsInApplication || target.OverridesMemberFor(this) || target.ReactsTo(Name);

        /// <summary>What a property gets for a value of any type: false for one that takes its value away, or none.</summary>
        [System.Diagnostics.CodeAnalysis.UnconditionalSuppressMessage("Trimming", "IL2026", Justification = "A conversion that is gone is one the value does not have.")]
        private protected bool ShouldSet(AvaloniaObject target, object? value, out object? converted)
        {
            converted = null;
            if (value == Data.BindingOperations.DoNothing) return false;
            if (value == UnsetValue) target.ClearValue(this);
            else if (Utilities.TypeUtilities.TryConvertImplicit(PropertyType, value, out converted)) return true;
            else StyledPropertyNonGenericHelper.ThrowInvalidValue(Name, value, nameof(value));
            return false;
        }
    }

    public abstract partial class AvaloniaProperty<TValue>
    {
        internal override bool HasChangedObservers => (_source ?? this)._changed != null;
        private protected override Type ValueType => typeof(TValue);
    }

    public abstract partial class DirectPropertyBase<TValue>
    {
        private protected override AvaloniaPropertyMetadata MetadataOf(object? value, uint says, Type? type) => new DirectPropertyMetadata<TValue>(Value<TValue>(value), Said(says).Mode, Said(says).Validates);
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

        /// <summary>The default of a property of this package that is the same for every class.</summary>
        private TValue TakeDefault()
        {
            _isTaken = true;
            var one = Value<TValue>(_default);
            _singleDefaultValue = one;
            return one;
        }

        private protected override void ForgetDefault() => _singleDefaultValue = default;

        private protected override AvaloniaPropertyMetadata MetadataOf(object? value, uint says, Type? type)
        {
            var (mode, validates, hasDefault) = Said(says);
            var made = new StyledPropertyMetadata<TValue>(hasDefault ? Value<TValue>(value) : default(Optional<TValue>), mode, null, validates);
            if (type != null) OverrideMetadata(type, made);
            return made;
        }

        private protected override uint KindOf(void* room)
        {
            ValueKind<TValue>.Enter();
            if (!HasObjects) ToSlot(GetDefaultValue(OwnerType), room);
            return ValueKind<TValue>.Of;
        }

        private protected override void TellClass(Type type)
        {
            var known = (void*)FerroClasses.Of(type);
            if (known == null) return;
            var metadata = GetMetadata(type);
            if (metadata.CoerceValue is not null) FerroCoercers.Give(this, _place.Slot.Address, known, _place.Slot.Kind, Id);
            if (HasObjects || _place.Slot.Kind == 1 || !s_defaults.TryGetValue(type, out var others) || Array.IndexOf(others.ToArray(), this) < 0) return;
            ulong* room = stackalloc ulong[4];
            ToSlot(metadata.DefaultValue, room);
            FerroImports.PropertyDefault(_place.Slot.Address, known, _place.Slot.Kind, room);
        }

        internal override void ValueChanged(AvaloniaObject target, BindingPriority priority, int flags, nint values)
        {
            if ((flags & (128 | 256)) != 0)
            {
                target.Shown(this, priority, flags, (ulong*)values);
                return;
            }
            var (old, value) = ((flags & 2) != 0 ? target.FromTold(this, (void*)values) : GetDefaultValue(target), target.FromTold(this, (void*)(values + 32)));
            // It may be no other value, which the object has from a stronger giver now. None twice is nothing for FerroUI, which may show a value of its own there.
            if ((flags & 8) != 0 && NeedsSync && !(HasObjects && ((FerroObjectForm*)(values + 32))->Number == 0) && EqualityComparer<TValue>.Default.Equals(old, value)) target.SyncPropertyToFerro(this, old, value);
            else target.ValueChanged(this, old, value, priority, (flags & 1) != 0, (flags & 4) != 0 || HasObjects && NeedsSync && target.IsInFerro((void*)(values + 32)));
        }

        /// <summary>What .NET makes of a value FerroUI is about to take: whether it is another one.</summary>
        internal override bool Coerce(AvaloniaObject target, nint value)
        {
            var given = target.FromTold(this, (void*)value);
            var coerced = CoerceValue(target, given);
            if (EqualityComparer<TValue>.Default.Equals(given, coerced)) return false;
            ToForm(target, coerced, (void*)value);
            return true;
        }

        /// <summary>Gives an object the value of a binding as its local one.</summary>
        internal override void RouteSetDirectValueUnchecked(AvaloniaObject target, PropertyStore.IValueEntry entry)
            => target.SetValue(this, PropertyStore.IValueEntry.TryGetValue<TValue>(entry, out var value) ? Allowed(target, value) : GetDefaultValue(target));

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

    /// <summary>A change with a value FerroUI has, which is known by a number (128 in the flags for the old one, 256 for the new one): its object is made when somebody reads it.</summary>
    internal sealed unsafe class ShownChange<T> : AvaloniaPropertyChangedEventArgs<T>
    {
        private readonly ulong _old, _new;

        internal ShownChange(AvaloniaObject target, StyledProperty<T> property, BindingPriority priority, int flags, ulong* values) : base(target, property, default, default, priority)
        {
            if ((flags & 128) == 0) OldValue = Given(values);
            if ((flags & 256) == 0) NewValue = Given(values + 4);
            (_old, _new, _unmade) = (values[0], values[4], (byte)(flags >> 7 & 3));
            // What came with the answer of a write is there until the next one.
            if ((flags & 16) != 0) _ = (OldValue, NewValue);

            T Given(ulong* form) => target.FromTold(property, form);
        }

        private protected override void Make(int side)
        {
            _unmade ^= (byte)side;
            var property = (StyledProperty<T>)Property;
            ValueForm form;
            // FerroUI has the old value for as long as the change is told.
            bool isThere = FerroImports.ToldValue(side == 1 ? _old : _new, &form);
            if (side == 1) OldValue = isThere ? property.Taken(Sender, NativeResources.Of(Sender, &form)) : property.GetDefaultValue(Sender);
            else NewValue = isThere ? property.Taken(Sender, NativeResources.Of(Sender, &form)) : Sender.GetValue(property);
        }
    }
}
