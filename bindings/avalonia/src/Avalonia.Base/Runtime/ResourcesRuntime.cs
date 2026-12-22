#nullable enable
namespace Avalonia.Controls
{
    /// <summary>One that is told when its resources, its variant or its owner change.</summary>
    internal interface IResourceListener
    {
        void Told(int what, int number);
    }

    /// <summary>The calls about resources (<c>managed_resources.rs</c>): FerroUI has the dictionaries, finds what is in them and tells who uses them.</summary>
    internal static unsafe partial class NativeResources
    {
        internal const int Changed = 1, Variant = 2, Owner = 4;
        /// <summary>Where a resource is looked for: in a dictionary itself, in what is in a provider, in a host, or in an element and what is around it.</summary>
        internal const int Itself = 0, Provider = 1, Host = 2, Around = 3;
        /// <summary>What an argument that is not valid is answered with: a key that is there already.</summary>
        private const int KeyIsThere = -2;

        internal const int Places = 1024;
        [ThreadStatic] private static Known? t_known;

        /// <summary>What .NET knows of the FerroUI of a thread: the texts and types that are its keys, at these places, and where it writes what elements
        /// answered (<c>ResourceAnswers</c> in <c>managed_resources.rs</c>).</summary>
        private sealed class Known
        {
            internal readonly object?[] Keys = new object?[Places];
            private readonly ResourceAnswers* _shared = FerroImports.ResourceAnswers();

            /// <summary>What an element answered to a question, 0 where that is not known or may be another answer now.</summary>
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            internal ulong Answered(nint element, ulong question)
            {
                var known = _shared->Answers + (((ulong)element + question * 0x9E3779B97F4A7C15) * 0xD6E8FEB86659FD93 >> 52);
                return known->Question == question && known->Object == (ulong)element && known->Version == *_shared->Version ? known->Answer : 0;
            }
        }

        /// <summary>The variant an element has, which is a question like that for a resource.</summary>
        internal static ThemeVariant VariantOf(StyledElement element)
            => ThemeVariant.Of((t_known ??= new()).Answered(element.NativeAddress, 1UL << 62) is not 0 and var known ? (int)known - 1 : FerroImports.VariantOf((void*)element.NativeAddress)) ?? ThemeVariant.Default;

        /// <summary>The number of a key, by which FerroUI knows it until another key comes to its place: for the next call, that is, so it is the last argument
        /// to be found. What .NET wrote before goes first, as it may run code that asks for other keys.</summary>
        internal static int KeyOf(object key)
        {
            ArgumentNullException.ThrowIfNull(key);
            FerroSharedRing.FlushIfPending();
            var keys = (t_known ??= new()).Keys;
            int place = RuntimeHelpers.GetHashCode(key) & (Places - 1);
            if (ReferenceEquals(keys[place], key)) return place;
            // Two keys of one place are both known, which one after the other would not be.
            if (keys[place] is not null && ReferenceEquals(keys[place ^= 1], key)) return place;
            keys[place] = Name(key, place) ? key : null;
            return place;
        }

        /// <summary>Has FerroUI know a key by a number: whether it is the same for as long as the object is.</summary>
        internal static bool Name(object key, int number)
        {
            KeyForm form = default;
            if (key is string text)
            {
                fixed (byte* bytes = FerroBound.Utf8(text, stackalloc byte[256], out form.Length))
                {
                    form.Text = bytes;
                    FerroImports.ResourceKey(number, &form);
                }
                return true;
            }
            if (key is Type type && typeof(AvaloniaObject).IsAssignableFrom(type) && FerroClasses.Of(type) is var known && FerroClasses.ClassOf(known) == type) form.Class = (void*)known;
            else (form.Object, form.Hash) = (NativeStyles.Keep(key), key.GetHashCode());
            FerroImports.ResourceKey(number, &form);
            return form.Class != null;
        }

        private static object? ReadKey(KeyForm* key)
            => key->Class != null ? FerroClasses.ClassOf((nint)key->Class) : key->Text != null ? Encoding.UTF8.GetString(key->Text, (int)key->Length) : ObjectAt(&key->Object);

        private static object? ObjectAt(FerroObjectForm* form) => default(FerroHeld).Read(in *form, 0);

        /// <summary>A resource as FerroUI has it: the place of the object, which <paramref name="holder"/> keeps, with its value where that is a number or a struct.</summary>
        private static ValueForm FormOf(AvaloniaObject holder, object? value)
        {
            ValueForm form = default;
            if (value is null) return form;
            form.Object = holder.KeepValue(value);
            form.Kind = PlainValues.Write(value, &form.Value);
            form.What = form.Kind != 0 ? 1 : 2;
            return form;
        }

        /// <summary>The content or the template FerroUI gave an element of its own.</summary>
        internal static object? Own(AvaloniaObject target, long property)
        {
            ValueForm form = default;
            FerroNative.Check(FerroImports.OwnObject(target.FerroHandle, property, &form));
            return Read(&form);
        }

        internal static object? Read(ValueForm* form) => form->What switch
        {
            1 => PlainValues.Read(form->Kind, &form->Value),
            2 => ObjectAt(&form->Object),
            3 => Encoding.UTF8.GetString(form->Text, (int)form->Length),
            4 => FerroObjects.Take<AvaloniaObject>(form->Value),
            6 => new ImmutableSolidColorBrush(Color.FromUInt32((uint)form->Value), BitConverter.UInt64BitsToDouble(form->Second)),
            7 => FerroElementBridge.ObjectOf((void*)form->Value),
            8 => AvaloniaProperty.UnsetValue,
            9 => BindingOperations.DoNothing,
            11 => new ReadOnlySpan<Color>((void*)form->Value, (int)form->Length).ToArray(),
            _ => null,
        };

        /// <summary>Has a converter of FerroUI convert a value, or back. It gives the value itself back where it is one already.</summary>
        internal static object? Convert(IFerroOwned converter, object? value, object? parameter, bool isBack)
        {
            ValueForm given = FormOf(NativeStyles.Values, value), with = FormOf(NativeStyles.Values, parameter), made;
            FerroNative.Check(FerroImports.Convert(converter.FerroHandle, isBack, &given, &with, &made));
            GC.KeepAlive(converter);
            return made.What == 10 ? value : Read(&made);
        }

        internal static bool Find(AvaloniaObject target, int where, object key, ThemeVariant? variant, out object? value) => Find(target, where, key, variant, out value, out _);

        /// <summary>Finds a resource. What an element answered before is read where FerroUI wrote it; what is not there FerroUI may know from the hosts around it,
        /// without a call back to .NET. Both hold until a resource changes.</summary>
        private static bool Find(AvaloniaObject target, int where, object key, ThemeVariant? variant, out object? value, out nint last)
        {
            Unsafe.SkipInit(out ValueForm found);
            int number = variant?.Number ?? 0, name = KeyOf(key), answer = -1;
            if (where >= Host)
            {
                var shared = (ValueForm*)t_known!.Answered(target.NativeAddress, (ulong)where << 62 | (ulong)name << 32 | (uint)number);
                if (shared != null && (value = Read(shared)) is not null) { last = 0; return true; }
                answer = FerroImports.ResourceKnown((void*)target.NativeAddress, where, name, number, &found);
            }
            if (answer < 0) answer = FerroCalls.ResourceFind((void*)target.NativeAddress, where, name, number, &found);
            value = answer > 0 ? Read(&found) : null;
            last = answer > 0 ? 0 : (nint)found.Value;
            return answer > 0;
        }

        /// <summary>Asks a host for a resource, and with an element all FerroUI has around it: the last of those is <paramref name="host"/> then.</summary>
        internal static bool FindFrom(ref IResourceHost? host, object key, ThemeVariant? theme, out object? value)
        {
            if (host is not StyledElement element) return host!.TryGetResource(key, theme, out value);
            if (Find(element, Around, key, theme, out value, out nint last)) return true;
            host = last == 0 ? null : AvaloniaObject.At(last) as IResourceHost;
            return false;
        }

        internal static bool Has(AvaloniaObject target) => FerroCalls.HasResources((void*)target.NativeAddress);

        /// <summary>Puts a resource into a dictionary: false when it is to be new and is there.</summary>
        internal static bool Put(AvaloniaObject dictionary, object key, object? value, bool isNew, bool isShared = true)
        {
            var form = value is IDeferredContent ? new() { What = 5, Kind = isShared ? 1 : 0, Object = dictionary.KeepValue(value) } : FormOf(dictionary, value);
            int status = FerroCalls.DictionaryPut((void*)dictionary.NativeAddress, KeyOf(key), &form, isNew);
            if (status == KeyIsThere) return false;
            FerroNative.Check(status);
            return true;
        }

        internal static int Ask(AvaloniaObject dictionary, int what, object? key = null) => FerroCalls.DictionaryAsk((void*)dictionary.NativeAddress, what, key is null ? 0 : KeyOf(key));

        internal static object[] KeysOf(AvaloniaObject dictionary)
        {
            var forms = new KeyForm[Ask(dictionary, 3)];
            var keys = new object[forms.Length];
            fixed (KeyForm* first = forms)
            {
                FerroImports.DictionaryKeys((void*)dictionary.NativeAddress, first, forms.Length);
                for (int i = 0; i < keys.Length; i++) keys[i] = ReadKey(first + i)!;
            }
            return keys;
        }

        /// <summary>The providers that are no objects of FerroUI, with one that stands for each.</summary>
        private static readonly ConditionalWeakTable<object, AvaloniaObject> s_others = new();

        internal static ulong HandleOf(IResourceProvider provider) => provider is AvaloniaObject known ? known.FerroHandle : s_others.GetValue(provider, static other =>
            other is IResourceDictionary ? new ResourceDictionary { MergedDictionaries = { new Other((IResourceProvider)other) } } : new Other((IResourceProvider)other)).FerroHandle;

        /// <summary>Stands for a provider of any class.</summary>
        internal sealed class Other(IResourceProvider provider) : ResourceProvider
        {
            public override bool HasResources => provider.HasResources;
            public override bool TryGetResource(object key, ThemeVariant? theme, out object? value) => provider.TryGetResource(key, theme, out value);
            protected override void OnAddOwner(IResourceHost owner) => provider.AddOwner(owner);
            protected override void OnRemoveOwner(IResourceHost owner) => provider.RemoveOwner(owner);
        }

        /// <summary>A list of .NET whose changes are made in the one FerroUI has for an object; <paramref name="told"/> gets each item that comes or goes.</summary>
        internal static AvaloniaList<T> ListOf<T>(AvaloniaObject owner, Func<T, ulong> handleOf, Action<T, bool>? told = null) where T : class
        {
            AvaloniaList<T> list = new() { ResetBehavior = ResetBehavior.Remove };
            list.CollectionChanged += (_, e) =>
            {
                Change(owner, e, list.Count, handleOf);
                foreach (T item in e.OldItems ?? Array.Empty<T>()) told?.Invoke(item, false);
                foreach (T item in e.NewItems ?? Array.Empty<T>()) told?.Invoke(item, true);
            };
            return list;
        }

        /// <summary>Makes a change of a list of .NET in the one FerroUI has, with how many it has now: a theme has styles of its own before those.</summary>
        internal static void Change<T>(AvaloniaObject owner, NotifyCollectionChangedEventArgs e, int count, Func<T, ulong> handleOf)
            => FerroCalls.ListChange((void*)owner.NativeAddress, count, e.OldStartingIndex, e.OldItems?.Count ?? 0, e.NewStartingIndex, e.NewItems?.Cast<T>().Select(handleOf).ToArray());

        internal static void Theme(AvaloniaObject dictionary, ThemeVariant variant, IThemeVariantProvider? provider)
        {
            if (provider is not null) provider.Key = variant;
            FerroCalls.ThemeDictionary((void*)dictionary.NativeAddress, variant.Number, provider is null ? 0 : HandleOf(provider));
        }

        /// <summary>Gives an element, a style or the application its dictionary, which it keeps.</summary>
        internal static T Give<T>(AvaloniaObject owner, T dictionary) where T : IResourceDictionary
        {
            ArgumentNullException.ThrowIfNull(dictionary);
            FerroCalls.ResourcesSet((void*)owner.NativeAddress, HandleOf(dictionary));
            return dictionary;
        }

        private static IResourceHost? HostOf(OwnerForm* owner) => (owner->IsThere == 0 ? null : owner->Element != null ? ObjectOf(owner->Element) : ObjectAt(&owner->Object)) as IResourceHost;

        internal static IResourceHost? OwnerOf(AvaloniaObject provider)
        {
            OwnerForm owner;
            FerroImports.ProviderOwner((void*)provider.NativeAddress, &owner);
            return HostOf(&owner);
        }

        internal static void SetOwner(AvaloniaObject provider, IResourceHost owner, bool isAdded)
        {
            ArgumentNullException.ThrowIfNull(owner);
            if (!isAdded && !ReferenceEquals(OwnerOf(provider), owner)) return;
            var form = new OwnerForm { IsThere = isAdded ? 1 : 0 };
            var host = (owner as AvaloniaObject)?.NativeAddress ?? 0;
            if (isAdded && host == 0) form.Object = provider.KeepValue(owner);
            FerroCalls.ProviderOwn((void*)provider.NativeAddress, (void*)host, &form);
        }

        internal static void Notify(AvaloniaObject target) => FerroCalls.ResourcesNotify((void*)target.NativeAddress);

        /// <summary>Has FerroUI tell an object of changes, once for each kind of them.</summary>
        internal static void Watch(AvaloniaObject target, int what, ref int watched)
        {
            if ((watched & what) != 0) return;
            watched |= what;
            FerroCalls.ResourcesWatch((void*)target.NativeAddress, what);
        }

        private static ulong PlaceOf(object? place) => place switch { IResourceProvider provider => HandleOf(provider), AvaloniaObject known => known.FerroHandle, _ => 0 };

        /// <summary>What a setter has for a resource (<see cref="SetterForm"/>) without a target, else the number of what has a property of that follow the
        /// resource (<see cref="FerroImports.StoreEnd"/>).</summary>
        internal static long Follow(AvaloniaObject? target, AvaloniaProperty property, (object Key, object? Place, ThemeVariant? Variant) resource, BindingPriority priority = default)
        {
            var (place, variant, of) = (PlaceOf(resource.Place), resource.Variant?.Number ?? 0, (nint)property.Slot.Address);
            return target is null
                ? (long)FerroImports.ResourceReference((void*)of, KeyOf(resource.Key), variant, place)
                : FerroCalls.ResourceFollow((void*)target.NativeAddress, (void*)of, KeyOf(resource.Key), variant, place, (int)priority);
        }

        internal static ThemeVariant VariantOf(int number)
        {
            KeyForm key = default;
            int inherited = FerroImports.VariantKey(number, &key);
            return new(ReadKey(&key)!, ThemeVariant.Of(inherited));
        }

        private static bool Has(object? provider) => provider is ResourceProvider { HasResources: true };

        private static bool Find(object? provider, KeyForm* key, int variant, ValueForm* found)
        {
            if (provider is not ResourceProvider known || ReadKey(key) is not { } asked || !known.TryGetResource(asked, ThemeVariant.Of(variant), out var value)) return false;
            *found = FormOf(known, value);
            return true;
        }

        private static void Owned(object? provider, OwnerForm* owner, bool isOwned) { if (HostOf(owner) is { } host) (provider as ResourceProvider)?.Owned(host, isOwned); }

        private static bool Build(FerroObjectForm* content, ValueForm* made)
        {
            if (FerroHeld.HolderOf(in *content) is not AvaloniaObject holder) return false;
            var built = (ObjectAt(content) as IDeferredContent)?.Build(null);
            *made = FormOf(holder, built is Templates.ITemplateResult result ? result.Result : built);
            return true;
        }

        /// <summary>The last text FerroUI reads, for each thread.</summary>
        [ThreadStatic] private static byte* t_text;

        private static void Native(FerroObjectForm* resource, ValueForm* native)
        {
            var value = ObjectAt(resource);
            if (value is ControlTheme theme && FerroHeld.HolderOf(in *resource) is { } holder) Hold((holder as IResourceProvider)?.Owner ?? holder, theme);
            if (NativeMedia.HandleOf(value) is not 0 and var handle) (native->What, native->Value) = (4, handle);
            else if (value is not null && AvaloniaObject.TextOf(value) is { } text)
            {
                Marshal.FreeCoTaskMem((nint)t_text);
                (native->What, native->Length) = (3, Encoding.UTF8.GetByteCount(text));
                native->Text = t_text = (byte*)Marshal.StringToCoTaskMemUTF8(text);
            }
        }

        private static byte Adapt(int property, ValueForm* form)
        {
            var target = AvaloniaProperty.OfNumber(property);
            var value = Read(form);
            var made = value is Color color && target.PropertyType == typeof(IBrush) ? new ImmutableSolidColorBrush(color) : value;
            if (!target.IsValidValue(made) && !Utilities.TypeUtilities.TryConvertImplicit(target.PropertyType, made, out made)) return 0;
            if (form->What == 2 && ReferenceEquals(made, value)) return 1;
            form->Object = made is null ? default : NativeStyles.Keep(made);
            return 2;
        }

        private static void Told(object? target, int what, int number) => (target as IResourceListener)?.Told(what, number);
        private static void OwnerTold(FerroObjectForm* owner, int number) => (ObjectAt(owner) as IResourceHost)?.NotifyHostedResourcesChanged(new(number));

        private static readonly ConditionalWeakTable<object, List<ControlTheme>> s_held = new();

        /// <summary>Has the owner of a dictionary keep a theme FerroUI uses from it, as long as FerroUI does: the brushes and templates are those of the theme,
        /// and the dictionary does not keep one that is made anew for each question, or was taken out.</summary>
        private static void Hold(object owner, ControlTheme theme)
        {
            var themes = s_held.GetOrCreateValue(owner);
            if (themes.Contains(theme)) return;
            // Those nobody uses any more go before the list takes more room.
            if (themes.Count == themes.Capacity) themes.RemoveAll(static known => !FerroImports.IsUsed((void*)known.NativeAddress));
            themes.Add(theme);
        }
    }

    /// <summary>A property that follows a resource: FerroUI finds it and hears when it is another one.</summary>
    internal sealed class ResourceExpression((object Key, object?, ThemeVariant?) resource, BindingPriority priority) : Data.Core.UntypedBindingExpressionBase(priority)
    {
        private long _number;

        public override string Description => $"DynamicResource {resource.Key}";
        protected override void StartCore() => _number = TryGetTarget(out var target) ? NativeResources.Follow(target, TargetProperty!, resource, Priority) : 0;
        protected override void StopCore() { if (System.Threading.Interlocked.Exchange(ref _number, 0) is not 0 and var number) FerroNative.Check(FerroImports.StoreEnd(number)); }
    }

    public abstract partial class ResourceProvider
    {
        public ResourceProvider(IResourceHost? owner) { if (owner != null) ((IResourceProvider)this).AddOwner(owner); }
        protected void RaiseResourcesChanged() => NativeResources.Notify(this);

        /// <summary>FerroUI tells the owner that it has other resources, after this.</summary>
        protected virtual void OnAddOwner(IResourceHost owner) { }
        protected virtual void OnRemoveOwner(IResourceHost owner) { }
        internal void Owned(IResourceHost owner, bool isOwned) { if (isOwned) OnAddOwner(owner); else OnRemoveOwner(owner); }
    }

    public partial class ResourceDictionary
    {
        private AvaloniaList<IResourceProvider>? _merged;
        private AvaloniaDictionary<ThemeVariant, IThemeVariantProvider>? _themed;

        protected sealed override void OnAddOwner(IResourceHost owner) { }
        protected sealed override void OnRemoveOwner(IResourceHost owner) { }
        ThemeVariant? IThemeVariantProvider.Key { get; set; }

        public IList<IResourceProvider> MergedDictionaries => _merged ??= NativeResources.ListOf<IResourceProvider>(this, NativeResources.HandleOf);

        public IDictionary<ThemeVariant, IThemeVariantProvider> ThemeDictionaries
        {
            get
            {
                if (_themed is not null) return _themed;
                _themed = new(2);
                _themed.ForEachItem((variant, themed) => NativeResources.Theme(this, variant, themed), (variant, _) => NativeResources.Theme(this, variant, null), () => throw new NotSupportedException("Dictionary reset not supported"));
                return _themed;
            }
        }

        public int Count => NativeResources.Ask(this, 3);
        public ICollection<object> Keys => NativeResources.KeysOf(this);
        public ICollection<object?> Values => NativeResources.KeysOf(this).Select(key => this[key]).ToArray();
        public object? this[object key] { get => TryGetValue(key, out var value) ? value : null; set => NativeResources.Put(this, key, value, isNew: false); }

        public void Add(object key, object? value)
        {
            if (!NativeResources.Put(this, key, value, isNew: true, value is not NotSharedDeferredItem)) throw new ArgumentException($"An item with the same key has already been added. Key: {key}");
        }

        public void SetItems(IEnumerable<KeyValuePair<object, object?>> values) { foreach (var (key, value) in values) this[key] = value; }
        public void EnsureCapacity(int capacity) { }
        public void Clear() => NativeResources.Ask(this, 2);
        public bool ContainsKey(object key) => NativeResources.Ask(this, 0, key ?? throw new ArgumentNullException(nameof(key))) != 0;
        public bool Remove(object key) => NativeResources.Ask(this, 1, key ?? throw new ArgumentNullException(nameof(key))) != 0;
        public bool TryGetValue(object key, out object? value) => NativeResources.Find(this, NativeResources.Itself, key, null, out value);

        public IEnumerator<KeyValuePair<object, object?>> GetEnumerator() => NativeResources.KeysOf(this).Select(key => new KeyValuePair<object, object?>(key, this[key])).GetEnumerator();
        bool ICollection<KeyValuePair<object, object?>>.Contains(KeyValuePair<object, object?> item) => TryGetValue(item.Key, out var value) && Equals(value, item.Value);
        void ICollection<KeyValuePair<object, object?>>.CopyTo(KeyValuePair<object, object?>[] array, int arrayIndex) { foreach (var item in this) array[arrayIndex++] = item; }
        bool ICollection<KeyValuePair<object, object?>>.Remove(KeyValuePair<object, object?> item) => ((ICollection<KeyValuePair<object, object?>>)this).Contains(item) && Remove(item.Key);
    }
}

namespace Avalonia.Styling
{
    public sealed partial class ThemeVariant
    {
        private static readonly Dictionary<int, ThemeVariant> s_known = new();
        private int _number;

        /// <summary>The number FerroUI has for the variant.</summary>
        internal int Number
        {
            get
            {
                if (_number != 0) return _number;
                int inherited = InheritVariant?.Number ?? 0;
                s_known.TryAdd(_number = FerroImports.Variant(NativeResources.KeyOf(Key), inherited), this);
                return _number;
            }
        }

        internal static ThemeVariant? Of(int number) => number switch
        {
            0 => null, 1 => Default, 2 => Light, 3 => Dark,
            _ => s_known.TryGetValue(number, out var known) ? known : s_known[number] = NativeResources.VariantOf(number),
        };

        public override bool Equals(object? obj) => obj is ThemeVariant variant && Equals(variant);
        public static bool operator ==(ThemeVariant? left, ThemeVariant? right) => Equals(left, right);
        public static bool operator !=(ThemeVariant? left, ThemeVariant? right) => !Equals(left, right);
    }
}
