using Avalonia.Reactive;

namespace Avalonia.Controls
{
    /// <summary>The calls about resources (<c>managed_resources.rs</c>): FerroUI has the dictionaries, finds what is in them and tells who uses them.</summary>
    internal static unsafe partial class NativeResources
    {
        /// <summary>Where a resource is looked for: in a dictionary itself, in what is in a provider, in a host, or in an element and what is around it.</summary>
        internal const int Itself = 0, Provider = 1, Host = 2, Around = 3;
        internal const int Places = 1024;
        /// <summary>The texts and types that are keys of the FerroUI of a thread, at their numbers, and where it writes what elements answered.</summary>
        [ThreadStatic] private static object?[]? t_keys;
        [ThreadStatic] private static ResourceAnswers* t_answers;

        /// <summary>What an element answered to a question (<c>managed_resources.rs</c>), 0 where that is not known or may be another answer now.</summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        private static ulong Answered(nint element, ulong question) => FerroResources.Answered(t_answers != null ? t_answers : (t_answers = FerroImports.ResourceAnswers()), element, question);

        /// <summary>The variant an element has, which is a question like that for a resource: below 0 FerroUI has to compare it with others, for which it may ask .NET.</summary>
        internal static ThemeVariant VariantOf(AvaloniaObject element)
            => ThemeVariant.Of((Answered(element.NativeAddress, 1UL << 62) is not 0 and var known ? (int)known - 1 : FerroImports.VariantOf((void*)element.NativeAddress)) is >= 0 and var number ? number : FerroCalls.VariantFind((void*)element.NativeAddress)) ?? ThemeVariant.Default;

        /// <summary>The number of a key, by which FerroUI knows it until another key comes to its place: for the next call, that is, so it is the last argument
        /// to be found. What .NET wrote before goes first, as it may run code that asks for other keys.</summary>
        internal static int KeyOf(object key)
        {
            ArgumentNullException.ThrowIfNull(key);
            FerroChanges.TakeIfPending();
            var keys = t_keys ??= new object?[Places];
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
            else (form.Object, form.Hash) = (KeptValues.Keep(key), key.GetHashCode());
            FerroImports.ResourceKey(number, &form);
            return form.Class != null;
        }

        internal static object? ReadKey(KeyForm* key)
            => key->Class != null ? FerroClasses.ClassOf((nint)key->Class) : key->Text != null ? Encoding.UTF8.GetString(key->Text, (int)key->Length) : ObjectAt(&key->Object);

        internal static object? ObjectAt(FerroObjectForm* form) => default(FerroHeld).Read(in *form, 0);

        /// <summary>Writes a resource as FerroUI has it: the place of the object, which <paramref name="holder"/> keeps, with its value where that is a number or a struct.
        /// A text without a holder lives until the next one.</summary>
        internal static bool Write(AvaloniaObject? holder, object? value, ValueForm* form)
        {
            *form = default;
            if (value is null) return true;
            if (holder is not null) form->Object = holder.KeepValue(value);
            else if (value is string text)
            {
                var kept = FerroImports.PeerText(text);
                form->Text = (byte*)kept->Data;
                (form->What, form->Length) = (3, kept->Whole);
                return true;
            }
            form->What = (form->Kind = PlainValues.Write(value, &form->Value)) != 0 ? 1 : 2;
            return true;
        }

        /// <summary>The content or the template FerroUI gave an element of its own.</summary>
        internal static object? Own(AvaloniaObject target, long property)
        {
            ValueForm form = default;
            FerroNative.Check(FerroImports.OwnObject(target.FerroHandle, property, &form));
            return Of(target, &form);
        }

        /// <summary>A value FerroUI has for a property of an object.</summary>
        internal static object? Of(AvaloniaObject target, ValueForm* form) => form->What == 12 && form->Kind == 6 ? target.TemplateOf(form->Value, form->Second) : Read(form);

        internal static object? Read(ValueForm* form) => form->What switch
        {
            1 => PlainValues.Read(form->Kind, &form->Value),
            2 => ObjectAt(&form->Object),
            3 => Encoding.UTF8.GetString(form->Text, (int)form->Length),
            4 => FerroObjects.Take<AvaloniaObject>(form->Value),
            6 => NativeMedia.Solid((uint)form->Value, BitConverter.UInt64BitsToDouble(form->Second)),
            7 => FerroElementBridge.ObjectOf((void*)form->Value),
            8 => (FerroElementBridge.ObjectOf((void*)form->Value) as AvaloniaObject)?.ItemAt((int)form->Second),
            11 => new ReadOnlySpan<Color>((void*)form->Value, (int)form->Length).ToArray(),
            12 => form->Kind switch { 1 => new Input.Cursor(form->Value), 2 => new BoxShadows(form->Value), 3 => new FontVariationSettings(form->Value), 5 => new FontFamily(form->Value), 7 => new Input.KeyGesture((Input.Key)form->Value, (Input.KeyModifiers)form->Second), 8 => ThemeVariant.Of((int)form->Value), _ => new GlyphRun(form->Value) },
            13 => (FerroElementBridge.ObjectOf((void*)form->Value) as AvaloniaObject)?.GivenItems,
            _ => null,
        };

        internal static bool Find(AvaloniaObject target, int where, object key, ThemeVariant? variant, out object? value) => Find(target, where, key, variant, out value, out _);

        /// <summary>Finds a resource. What an element answered before is read where FerroUI wrote it; what is not there FerroUI may know from the hosts around it,
        /// without a call back to .NET. Both hold until a resource changes.</summary>
        private static bool Find(AvaloniaObject target, int where, object key, ThemeVariant? variant, out object? value, out nint last)
        {
            Unsafe.SkipInit(out ValueForm found);
            int number = variant?.Number ?? 0, name = KeyOf(key), answer = -1;
            if (where >= Host)
            {
                var shared = (ValueForm*)Answered(target.NativeAddress, (ulong)where << 62 | (ulong)name << 32 | (uint)number);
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

        /// <summary>The styles and providers that are no objects of FerroUI, with one that stands for each.</summary>
        private static readonly ConditionalWeakTable<object, AvaloniaObject> s_others = new();

        /// <summary>The object of FerroUI for a style or a provider of any class. What another <see cref="IStyle"/> has loaded is in one of its own; one of an application
        /// answers for its resources itself, what one of this package includes does that: an include loads its document when it is asked whether that has any.</summary>
        internal static ulong HandleOf(object one) => one is AvaloniaObject known ? known.FerroHandle : s_others.GetValue(one, static other =>
        {
            var provider = other is IResourceProvider own ? new Other(own) : null;
            if (other is not IStyle style) return other is IResourceDictionary ? new ResourceDictionary { MergedDictionaries = { provider! } } : provider!;
            bool isInclude = OwnAssemblies.Contains(other.GetType());
            if (isInclude) _ = style.HasResources;
            Styles styles = [.. style.Children ?? []];
            if (!isInclude && provider is not null) styles.Resources.MergedDictionaries.Add(provider);
            return styles;
        }).FerroHandle;

        internal sealed class Other(IResourceProvider provider) : ResourceProvider
        {
            public override bool HasResources => provider.HasResources;
            public override bool TryGetResource(object key, ThemeVariant? theme, out object? value) => provider.TryGetResource(key, theme, out value);
            protected override void OnAddOwner(IResourceHost owner) => provider.AddOwner(owner);
            protected override void OnRemoveOwner(IResourceHost owner) => provider.RemoveOwner(owner);
        }

        /// <summary>A list of .NET whose changes are made in the one FerroUI has for an object.</summary>
        internal static AvaloniaList<T> ListOf<T>(AvaloniaObject owner) where T : class => Told(owner, new AvaloniaList<T> { ResetBehavior = ResetBehavior.Remove }, HandleOf);

        internal static TList Told<TList>(AvaloniaObject owner, TList list, Func<object, ulong> handleOf) where TList : IList, INotifyCollectionChanged
        {
            list.CollectionChanged += (_, e) => Change(owner, e, list.Count, handleOf);
            return list;
        }

        /// <summary>Makes a change of a list of .NET in the one FerroUI has, with how many it has now: a theme has styles of its own before those.</summary>
        internal static void Change(AvaloniaObject owner, NotifyCollectionChangedEventArgs e, int count, Func<object, ulong>? handleOf = null)
            => FerroCalls.ListChange((void*)owner.NativeAddress, count, e.OldStartingIndex, e.OldItems?.Count ?? 0, e.NewStartingIndex, Among.Handles(e.NewItems, handleOf ?? HandleOf));

        /// <summary>A dictionary with something for each variant, whose changes are made in FerroUI: with nothing for a variant that has none any more.</summary>
        internal static AvaloniaDictionary<ThemeVariant, T> ByVariant<T>(AvaloniaObject owner) where T : class, IResourceProvider
        {
            AvaloniaDictionary<ThemeVariant, T> all = new(2);
            all.ForEachItem(Use, (variant, _) => Use(variant, null), static () => throw new NotSupportedException("Dictionary reset not supported"));
            return all;

            void Use(ThemeVariant variant, T? themed)
            {
                if (themed is IThemeVariantProvider provider) provider.Key = variant;
                FerroCalls.ThemeDictionary((void*)owner.NativeAddress, variant.Number, themed is null ? 0 : HandleOf(themed));
            }
        }

        /// <summary>Gives an element, a style or the application its dictionary, which it keeps.</summary>
        internal static T Give<T>(AvaloniaObject owner, T dictionary) where T : IResourceDictionary
        {
            ArgumentNullException.ThrowIfNull(dictionary);
            FerroCalls.ResourcesSet((void*)owner.NativeAddress, HandleOf(dictionary));
            return dictionary;
        }

        internal static IResourceHost? OwnerOf(AvaloniaObject provider)
        {
            ValueForm owner;
            FerroImports.ProviderOwner((void*)provider.NativeAddress, &owner);
            return Read(&owner) as IResourceHost;
        }

        internal static void SetOwner(AvaloniaObject provider, IResourceHost owner, bool isAdded)
        {
            ArgumentNullException.ThrowIfNull(owner);
            if (!isAdded && !ReferenceEquals(OwnerOf(provider), owner)) return;
            var host = (owner as AvaloniaObject)?.NativeAddress ?? 0;
            var form = isAdded && host == 0 ? provider.KeepValue(owner) : default;
            FerroCalls.ProviderOwn((void*)provider.NativeAddress, (void*)host, &form, isAdded);
        }

        private static bool Build(FerroObjectForm* content, ValueForm* made)
        {
            if (FerroHeld.HolderOf(in *content) is not AvaloniaObject holder) return false;
            var built = (ObjectAt(content) as IDeferredContent)?.Build(null);
            return Write(holder, built is Templates.ITemplateResult result ? result.Result : built, made);
        }

        private static void Native(FerroObjectForm* resource, ValueForm* native)
        {
            var value = ObjectAt(resource);
            var handle = NativeMedia.HandleOf(value);
            Write(null, handle != 0 || value is null ? null : AvaloniaObject.TextOf(value), native);
            if (handle == 0) return;
            (native->What, native->Value) = (4, handle);
            // The brushes and templates of a theme are those of .NET, and the dictionary does not keep one that is made anew for each question, or was taken out.
            if (value is ControlTheme && FerroHeld.HolderOf(in *resource) is AvaloniaObject holder) native->Object = ((holder as IResourceProvider)?.Owner as AvaloniaObject ?? holder).KeepValue(value);
        }

        /// <summary>A value FerroUI has as one of a type of .NET: a member of an enumeration is its number there, and a transform its words. The converters of
        /// types are not asked: every program would have them, and FerroUI has no other value as a text.</summary>
        internal static bool TryTake(Type to, object? value, out object? made)
        {
            made = value;
            if (value is null) return !to.IsValueType || Nullable.GetUnderlyingType(to) is not null;
            to = Nullable.GetUnderlyingType(to) ?? to;
            if (to.IsInstanceOfType(value)) return true;
            made = value switch
            {
                string words => to.IsEnum && Enum.TryParse(to, words, out var member) ? member : to.IsAssignableFrom(typeof(Media.Transformation.TransformOperations)) ? Media.Transformation.TransformOperations.Parse(words) : null,
                IConvertible number => to.IsEnum ? Enum.ToObject(to, value) : to.IsPrimitive || to == typeof(decimal) ? Utilities.TypeUtilities.Number(number, Type.GetTypeCode(to)) : null,
                _ => null,
            };
            return made is not null;
        }

        /// <summary>Gives each object of a list a place, with the one that holds the list: how many there are, and none of them where there is no room for all.</summary>
        private static int Each(FerroObjectForm* list, FerroObjectForm* to, int room)
        {
            if (FerroHeld.HolderOf(in *list) is not AvaloniaObject holder || ObjectAt(list) is not IEnumerable<object> all) return 0;
            object[] each = [.. all];
            for (int i = 0; each.Length <= room && i < each.Length; i++) to[i] = holder.KeepValue(each[i]);
            return each.Length;
        }

        private static int Adapt(int property, ValueForm* form) => Adapt(null, property, form);

        /// <summary>Makes a value of FerroUI one of a property: a resource, or what a class of FerroUI gave the property beside it of <paramref name="owner"/>, which keeps it then.</summary>
        [System.Diagnostics.CodeAnalysis.UnconditionalSuppressMessage("Trimming", "IL2026", Justification = TrimmingMessages.ImplicitTypeConversionSupressWarningMessage)]
        internal static int Adapt(AvaloniaObject? owner, int property, ValueForm* form)
        {
            var target = AvaloniaProperty.OfNumber(property);
            var value = Read(form);
            var made = value is Color color && target.PropertyType == typeof(IBrush) ? new ImmutableSolidColorBrush(color) : value;
            bool isOne = target.IsValidValue(made) || (owner is null ? Utilities.TypeUtilities.TryConvertImplicit(target.PropertyType, made, out made)
                : TryTake(target.PropertyType, made, out made));
            if (!isOne || owner != null && Equals(owner.GetValue(target), made)) return 0;
            if (owner is null && form->What == 2 && ReferenceEquals(made, value)) return 1;
            form->Object = owner != null ? owner.KeepValue(made) : made is null ? default : KeptValues.Keep(made);
            return 2;
        }
    }

    public static partial class ResourceNodeExtensions
    {
        /// <summary>The resource of a key as a host finds it: now, and whenever the resources there are others or, where no theme is given, the theme is.</summary>
        private static IObservable<object?> Follow(IResourceHost host, object key, ThemeVariant? theme, Func<object?, object?>? converter) => Observable.Create<object?>(observer =>
        {
            var themed = theme is null ? host as IThemeVariantHost : null;
            void Tell()
            {
                var value = host.FindResource(theme ?? themed?.ActualThemeVariant, key) ?? AvaloniaProperty.UnsetValue;
                observer.OnNext(converter?.Invoke(value) ?? value);
            }
            EventHandler<ResourcesChangedEventArgs> others = (_, _) => Tell();
            EventHandler variant = (_, _) => Tell();
            host.ResourcesChanged += others;
            themed?.ActualThemeVariantChanged += variant;
            Tell();
            return Disposable.Create(() => { host.ResourcesChanged -= others; themed?.ActualThemeVariantChanged -= variant; });
        });

        /// <summary>The same for the host a provider has, whichever that is by now.</summary>
        private static IObservable<object?> Follow(IResourceProvider provider, object key, ThemeVariant? theme, Func<object?, object?>? converter) => Observable.Create<object?>(observer =>
        {
            IDisposable? follows = null;
            void Move(object? sender, EventArgs e) { follows?.Dispose(); follows = provider.Owner is { } owner ? Follow(owner, key, theme, converter).Subscribe(observer) : null; }
            provider.OwnerChanged += Move;
            Move(null, EventArgs.Empty);
            return Disposable.Create(() => { provider.OwnerChanged -= Move; follows?.Dispose(); });
        });
    }

    public abstract partial class ResourceProvider
    {
        public ResourceProvider(IResourceHost? owner) { if (owner != null) ((IResourceProvider)this).AddOwner(owner); }
        /// <summary>FerroUI tells the owner that it has other resources, after this.</summary>
        internal void Owned(IResourceHost owner, bool isOwned) { if (isOwned) OnAddOwner(owner); else OnRemoveOwner(owner); }
    }

    public unsafe partial class ResourceDictionary
    {
        public ICollection<object> Keys
        {
            get
            {
                var forms = new KeyForm[Count];
                fixed (KeyForm* first = forms) FerroImports.DictionaryKeys((void*)NativeAddress, first, forms.Length);
                return Array.ConvertAll(forms, static key => NativeResources.ReadKey(&key)!);
            }
        }

        public object? this[object key] { get => TryGetValue(key, out var value) ? value : null; set => Put(key, value, isNew: false); }
        public void Add(object key, object? value) => Put(key, value, isNew: true);

        private void Put(object key, object? value, bool isNew)
        {
            ValueForm form;
            if (value is IDeferredContent) form = new() { What = 5, Kind = value is NotSharedDeferredItem ? 0 : 1, Object = KeepValue(value) };
            else NativeResources.Write(this, value, &form);
            FerroCalls.DictionaryPut((void*)NativeAddress, NativeResources.KeyOf(key), &form, isNew);
        }

        public void SetItems(IEnumerable<KeyValuePair<object, object?>> values) { foreach (var (key, value) in values) this[key] = value; }
        public bool TryGetValue(object key, out object? value) => NativeResources.Find(this, NativeResources.Itself, key, null, out value);

        /// <summary>What the dictionary has itself, as it is now.</summary>
        private Dictionary<object, object?> _inner => new(Array.ConvertAll((object[])Keys, key => KeyValuePair.Create(key, this[key])));
        bool ICollection<KeyValuePair<object, object>>.Contains(KeyValuePair<object, object> item) => TryGetValue(item.Key, out var value) && Equals(value, item.Value);
        bool ICollection<KeyValuePair<object, object>>.Remove(KeyValuePair<object, object> item) => ((ICollection<KeyValuePair<object, object>>)this).Contains(item) && Remove(item.Key);
    }
}

namespace Avalonia.Styling
{
    public sealed partial record ThemeVariant
    {
        private static readonly Dictionary<int, ThemeVariant> s_known = new();

        /// <summary>The number FerroUI has for the variant. The one of its key holds for the next call, and comes last.</summary>
        internal int Number
        {
            get
            {
                if (field == 0) s_known.TryAdd(field = FerroImports.Variant(InheritVariant?.Number ?? 0, NativeResources.KeyOf(Key)), this);
                return field;
            }
        }

        internal static unsafe ThemeVariant? Of(int number)
        {
            if (number < 4) return number switch { 0 => null, 1 => Default, 2 => Light, _ => Dark };
            if (s_known.TryGetValue(number, out var known)) return known;
            KeyForm key;
            int inherited = FerroImports.VariantKey(number, &key);
            return s_known[number] = new(NativeResources.ReadKey(&key)!, Of(inherited));
        }
    }
}
