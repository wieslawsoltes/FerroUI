#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using Avalonia.Collections;
using Avalonia.Data;
using Avalonia.Media;
using Avalonia.Media.Immutable;
using Avalonia.Styling;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Controls
{
    /// <summary>One that is told when its resources, its variant or its owner change.</summary>
    internal interface IResourceListener
    {
        void Told(int what, int number);
    }

    /// <summary>The calls about resources (<c>managed_resources.rs</c>): FerroUI has the dictionaries, finds what is in them and tells who uses them.</summary>
    internal static unsafe class NativeResources
    {
        internal const int Changed = 1, Variant = 2, Owner = 4;
        /// <summary>What an argument that is not valid is answered with: a key that is there already.</summary>
        private const int KeyIsThere = -2;

        static NativeResources()
        {
            var calls = new ResourceCalls { Has = &Has, Find = &Find, Owned = &Owned, Build = &Build, Native = &Native, Adapt = &Adapt, Told = &Told, OwnerTold = &OwnerTold };
            FerroImports.ResourceCalls(&calls);
        }

        /// <summary>A key as FerroUI takes it. It lives on the stack.</summary>
        private struct Key
        {
            private const int Size = 200;
            public KeyForm Form;
            private fixed byte _room[Size];
            private void* _memory;

            public static void Write(Key* at, object key)
            {
                ArgumentNullException.ThrowIfNull(key);
                at->Form = default;
                at->_memory = null;
                if (key is string text)
                {
                    int most = Encoding.UTF8.GetMaxByteCount(text.Length);
                    at->Form.Text = most <= Size ? at->_room : (byte*)(at->_memory = NativeMemory.Alloc((nuint)most));
                    at->Form.Length = Encoding.UTF8.GetBytes(text, new Span<byte>(at->Form.Text, most));
                }
                else if (key is Type type && typeof(AvaloniaObject).IsAssignableFrom(type) && FerroClasses.Of(type) is var known && FerroClasses.ClassOf(known) == type) at->Form.Class = (void*)known;
                else (at->Form.Object, at->Form.Hash) = (NativeStyles.Keep(key), key.GetHashCode());
            }

            public void Free() => NativeMemory.Free(_memory);
        }

        private static object? ReadKey(KeyForm* key)
            => key->Class != null ? FerroClasses.ClassOf((nint)key->Class) : key->Text != null ? Encoding.UTF8.GetString(key->Text, (int)key->Length) : default(FerroHeld).Read(in key->Object, 0);

        /// <summary>Writes a resource as FerroUI has it: a number, a struct, or the place of an object <paramref name="holder"/> keeps.</summary>
        private static void Write(AvaloniaObject holder, object? value, ValueForm* form)
        {
            *form = default;
            form->Kind = value switch
            {
                null => 0,
                double number => Put(2, number), bool state => Put(3, state), int number => Put(4, number), Thickness sides => Put(5, sides), CornerRadius corners => Put(6, corners),
                Rect rect => Put(7, rect), Point point => Put(8, point), Size size => Put(9, size), Vector vector => Put(10, vector), Color color => Put(11, color),
                _ => Keep(),
            };

            int Put<T>(int kind, T plain) where T : unmanaged { (form->What, *(T*)&form->Value) = (1, plain); return kind; }
            int Keep() { (form->What, *(FerroObjectForm*)&form->Value) = (2, holder.KeepValue(value)); return 0; }
        }

        private static object? Read(ValueForm* form) => form->What switch
        {
            1 => form->Kind switch
            {
                2 => *(double*)&form->Value, 3 => *(bool*)&form->Value, 4 => *(int*)&form->Value, 5 => *(Thickness*)&form->Value, 6 => *(CornerRadius*)&form->Value, 7 => *(Rect*)&form->Value,
                8 => *(Point*)&form->Value, 9 => *(Size*)&form->Value, 10 => *(Vector*)&form->Value, 11 => *(Color*)&form->Value, 12 => (long)form->Value, _ => (object?)null,
            },
            2 => default(FerroHeld).Read(in *(FerroObjectForm*)&form->Value, 0),
            3 => Encoding.UTF8.GetString(form->Text, (int)form->Length),
            4 => FerroObjects.Take<AvaloniaObject>(form->Value),
            6 => new ImmutableSolidColorBrush(Color.FromUInt32((uint)form->Value), BitConverter.UInt64BitsToDouble(form->Second)),
            _ => null,
        };

        internal static bool Find(AvaloniaObject target, int where, object key, ThemeVariant? variant, out object? value)
        {
            Key asked;
            Key.Write(&asked, key);
            ValueForm found = default;
            bool isThere;
            FerroElementBridge.Enter();
            try { isThere = FerroImports.ResourceFind((void*)target.NativeAddress, where, &asked.Form, variant?.Number ?? 0, &found); }
            finally { asked.Free(); FerroElementBridge.Leave(); }
            value = isThere ? Read(&found) : null;
            return isThere;
        }

        internal static bool Has(AvaloniaObject target) => FerroImports.HasResources((void*)target.NativeAddress);

        /// <summary>Puts a resource into a dictionary: false when it is to be new and is there.</summary>
        internal static bool Put(AvaloniaObject dictionary, object key, object? value, bool isNew, bool isShared = true)
        {
            Key placed;
            Key.Write(&placed, key);
            ValueForm form;
            if (value is IDeferredContent or Func<IServiceProvider?, object?>)
            {
                form = new() { What = 5, Kind = isShared ? 1 : 0 };
                *(FerroObjectForm*)&form.Value = dictionary.KeepValue(value);
            }
            else Write(dictionary, value, &form);
            int status;
            FerroElementBridge.Enter();
            try { status = FerroImports.DictionaryPut((void*)dictionary.NativeAddress, &placed.Form, &form, isNew); }
            finally { placed.Free(); FerroElementBridge.Leave(); }
            if (status == KeyIsThere) return false;
            FerroNative.Check(status);
            return true;
        }

        internal static int Ask(AvaloniaObject dictionary, int what, object? key = null)
        {
            Key asked = default;
            if (key is not null) Key.Write(&asked, key);
            FerroElementBridge.Enter();
            try { return FerroImports.DictionaryAsk((void*)dictionary.NativeAddress, what, &asked.Form); }
            finally { asked.Free(); FerroElementBridge.Leave(); }
        }

        internal static object[] KeysOf(AvaloniaObject dictionary)
        {
            var forms = new KeyForm[Ask(dictionary, 3)];
            fixed (KeyForm* first = forms)
            {
                int count = FerroImports.DictionaryKeys((void*)dictionary.NativeAddress, first, forms.Length);
                var keys = new object[count];
                for (int i = 0; i < count; i++) keys[i] = ReadKey(first + i)!;
                return keys;
            }
        }

        /// <summary>The providers that are no objects of FerroUI, with one that stands for each.</summary>
        private static readonly ConditionalWeakTable<object, AvaloniaObject> s_others = new();

        private delegate bool Finds(object key, ThemeVariant? theme, out object? value);

        /// <summary>Whether a dictionary of an application answers itself.</summary>
        private static bool Answers(IResourceProvider provider)
            => provider is ResourceDictionary known && provider.GetType() != typeof(ResourceDictionary) && ((Finds)known.TryGetResource).Method.DeclaringType != typeof(ResourceDictionary);

        private static ulong HandleOf(IResourceProvider provider) => provider is AvaloniaObject known && !Answers(provider) ? known.FerroHandle : s_others.GetValue(provider, static other =>
            other is IResourceDictionary ? new ResourceDictionary { MergedDictionaries = { new Other((IResourceProvider)other) } } : new Other((IResourceProvider)other)).FerroHandle;

        internal static ResourceProvider StandIn(IResourceProvider provider) => new Other(provider);

        /// <summary>Stands for a provider of any class.</summary>
        private sealed class Other(IResourceProvider provider) : ResourceProvider
        {
            public override bool HasResources => provider.HasResources;
            public override bool TryGetResource(object key, ThemeVariant? theme, out object? value) => provider.TryGetResource(key, theme, out value);
            protected override void OnAddOwner(IResourceHost owner) => provider.AddOwner(owner);
            protected override void OnRemoveOwner(IResourceHost owner) => provider.RemoveOwner(owner);
        }

        internal static void Change(AvaloniaObject dictionary, NotifyCollectionChangedEventArgs e)
        {
            var added = e.NewItems?.Cast<IResourceProvider>().Select(HandleOf).ToArray() ?? [];
            FerroElementBridge.Call(() =>
            {
                fixed (ulong* first = added) return FerroImports.MergedChange((void*)dictionary.NativeAddress, Math.Max(e.OldStartingIndex, 0) is var at && e.OldItems is null ? e.NewStartingIndex : at, e.OldItems?.Count ?? 0, first, added.Length);
            });
        }

        internal static void Theme(AvaloniaObject dictionary, ThemeVariant variant, IResourceProvider? provider)
        {
            if (provider is IThemeVariantProvider themed) themed.Key = variant;
            FerroElementBridge.Call(() => FerroImports.ThemeDictionary((void*)dictionary.NativeAddress, variant.Number, provider is null ? 0 : HandleOf(provider)));
        }

        /// <summary>Gives an element, a style or the application its dictionary, which it keeps.</summary>
        internal static T Give<T>(AvaloniaObject owner, T dictionary) where T : IResourceDictionary
        {
            FerroElementBridge.Call(() => FerroImports.ResourcesSet((void*)owner.NativeAddress, HandleOf(dictionary)));
            return dictionary;
        }

        private static IResourceHost? HostOf(OwnerForm* owner)
            => owner->IsThere == 0 ? null : owner->Element != null ? GCHandle.FromIntPtr((nint)owner->Element).Target as IResourceHost
                : default(FerroHeld).Read(in owner->Object, 0) as IResourceHost ?? Application?.Invoke();

        /// <summary>The application, which is in another assembly.</summary>
        internal static Func<IResourceHost?>? Application;

        internal static IResourceHost? OwnerOf(AvaloniaObject provider)
        {
            OwnerForm owner;
            FerroImports.ProviderOwner((void*)provider.NativeAddress, &owner);
            return HostOf(&owner);
        }

        internal static void AddOwner(AvaloniaObject provider, IResourceHost owner)
        {
            ArgumentNullException.ThrowIfNull(owner);
            var form = new OwnerForm { IsThere = 1 };
            var host = (owner as AvaloniaObject)?.NativeAddress ?? 0;
            if (host == 0) form.Object = provider.KeepValue(owner);
            Own(provider, host, form);
        }

        internal static void RemoveOwner(AvaloniaObject provider, IResourceHost owner)
        {
            ArgumentNullException.ThrowIfNull(owner);
            if (ReferenceEquals(OwnerOf(provider), owner)) Own(provider, 0, default);
        }

        private static void Own(AvaloniaObject provider, nint host, OwnerForm form)
        {
            int status = 0;
            FerroElementBridge.Enter();
            try { status = FerroImports.ProviderOwn((void*)provider.NativeAddress, (void*)host, &form); }
            finally { FerroElementBridge.Leave(); }
            NativeStyles.Check(status);
        }

        internal static void Notify(AvaloniaObject target) => FerroElementBridge.Call(() => FerroImports.ResourcesNotify((void*)target.NativeAddress));

        /// <summary>Has FerroUI tell an object of changes, once for each kind of them.</summary>
        internal static void Watch(AvaloniaObject target, int what, ref int watched)
        {
            if ((watched & what) != 0) return;
            watched |= what;
            FerroNative.Check(FerroImports.ResourcesWatch((void*)target.NativeAddress, what));
        }

        private static ulong PlaceOf(object? place) => place switch { IResourceProvider provider => HandleOf(provider), AvaloniaObject known => known.FerroHandle, _ => 0 };

        /// <summary>What a setter has for a resource (<see cref="SetterForm"/>).</summary>
        internal static ulong ReferenceTo(AvaloniaProperty property, (object Key, object? Place, ThemeVariant? Variant) resource)
        {
            Key key;
            Key.Write(&key, resource.Key);
            try { return (ulong)FerroImports.ResourceReference((void*)property.Slot.Address, &key.Form, resource.Variant?.Number ?? 0, PlaceOf(resource.Place)); }
            finally { key.Free(); }
        }

        /// <summary>Has a property follow a resource: the number of what does (<see cref="FerroSlots.End"/>).</summary>
        internal static long Follow(AvaloniaObject target, AvaloniaProperty property, (object Key, object? Place, ThemeVariant? Variant) resource, BindingPriority priority)
        {
            Key key;
            Key.Write(&key, resource.Key);
            FerroElementBridge.Enter();
            try { return FerroImports.ResourceFollow((void*)target.NativeAddress, (void*)property.Slot.Address, &key.Form, resource.Variant?.Number ?? 0, PlaceOf(resource.Place), (int)priority); }
            finally { key.Free(); FerroElementBridge.Leave(); }
        }

        internal static int NumberOf(ThemeVariant variant)
        {
            Key key;
            Key.Write(&key, variant.Key);
            try { return FerroImports.Variant(&key.Form, variant.InheritVariant?.Number ?? 0); }
            finally { key.Free(); }
        }

        internal static ThemeVariant VariantOf(int number)
        {
            KeyForm key = default;
            int inherited = FerroImports.VariantKey(number, &key);
            return new(ReadKey(&key)!, ThemeVariant.Of(inherited));
        }

        private static object? Target(void* data) => GCHandle.FromIntPtr((nint)data).Target;

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static byte Has(void* data)
        {
            try { return Target(data) is ResourceProvider { HasResources: true } ? (byte)1 : (byte)0; }
            catch (Exception e) { FerroElementBridge.Failed(e); return 0; }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static byte Find(void* data, KeyForm* key, int variant, ValueForm* found)
        {
            try
            {
                if (Target(data) is not ResourceProvider provider || ReadKey(key) is not { } asked || !provider.TryGetResource(asked, ThemeVariant.Of(variant), out var value)) return 0;
                Write(provider, value, found);
                return 1;
            }
            catch (Exception e) { FerroElementBridge.Failed(e); return 0; }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void Owned(void* data, OwnerForm* owner, byte isOwned)
        {
            try { if (Target(data) is ResourceProvider provider && HostOf(owner) is { } host) provider.Owned(host, isOwned != 0); }
            catch (Exception e) { FerroElementBridge.Failed(e); }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static byte Build(FerroObjectForm* content, ValueForm* made)
        {
            try
            {
                if (FerroHeld.HolderOf(in *content) is not AvaloniaObject holder) return 0;
                var built = default(FerroHeld).Read(in *content, 0) switch { IDeferredContent known => known.Build(null), Func<IServiceProvider?, object?> factory => factory(null), _ => null };
                Write(holder, built is Templates.ITemplateResult result ? result.Result : built, made);
                return 1;
            }
            catch (Exception e) { FerroElementBridge.Failed(e); return 0; }
        }

        /// <summary>What FerroUI takes a resource as.</summary>
        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void Native(FerroObjectForm* resource, ValueForm* native)
        {
            try
            {
                var value = default(FerroHeld).Read(in *resource, 0);
                if (value is ControlTheme theme && FerroHeld.HolderOf(in *resource) is { } holder) s_found.GetOrCreateValue((holder as IResourceProvider)?.Owner ?? holder).Add(theme);
                if (NativeMedia.HandleOf(value) is not 0 and var handle) (native->What, native->Value) = (4, handle);
                else if (value is not null && AvaloniaObject.TextOf(value) is { } text)
                {
                    s_text = Encoding.UTF8.GetBytes(text + '\0');
                    if (s_pinned.IsAllocated) s_pinned.Free();
                    s_pinned = GCHandle.Alloc(s_text, GCHandleType.Pinned);
                    (native->What, native->Length) = (3, s_text.Length - 1);
                    native->Text = (byte*)s_pinned.AddrOfPinnedObject();
                }
            }
            catch (Exception e) { FerroElementBridge.Failed(e); }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static byte Adapt(int property, ValueForm* form)
        {
            try
            {
                var target = AvaloniaProperty.OfNumber(property);
                var value = Read(form);
                var made = value is Color color && target.PropertyType == typeof(IBrush) ? new ImmutableSolidColorBrush(color) : value;
                if (!target.IsValidValue(made) && !Utilities.TypeUtilities.TryConvertImplicit(target.PropertyType, made, out made)) return 0;
                if (form->What == 2 && ReferenceEquals(made, value)) return 1;
                *(FerroObjectForm*)&form->Value = made is null ? default : NativeStyles.Keep(made);
                return 2;
            }
            catch (Exception e) { FerroElementBridge.Failed(e); return 0; }
        }

        /// <summary>The last text FerroUI reads.</summary>
        private static byte[]? s_text;
        private static GCHandle s_pinned;

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void Told(void* data, int what, int number)
        {
            try { (Target(data) as IResourceListener)?.Told(what, number); }
            catch (Exception e) { FerroElementBridge.Failed(e); }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void OwnerTold(FerroObjectForm* owner, int number)
        {
            try { (default(FerroHeld).Read(in *owner, 0) as IResourceHost)?.NotifyHostedResourcesChanged(new(number)); }
            catch (Exception e) { FerroElementBridge.Failed(e); }
        }

        private static readonly ConditionalWeakTable<object, Found> s_found = new();

        /// <summary>The themes FerroUI uses from the dictionaries of an owner. Their brushes and templates are theirs, so the owner keeps them as long
        /// as FerroUI uses them: a dictionary does not when a theme is made anew for each question, or was taken out.</summary>
        private sealed class Found
        {
            private readonly List<ControlTheme> _themes = new();
            private int _room = 8;

            public void Add(ControlTheme theme)
            {
                if (_themes.Contains(theme)) return;
                if (_themes.Count >= _room)
                {
                    _themes.RemoveAll(static known => !FerroImports.IsUsed((void*)known.NativeAddress));
                    _room = Math.Max(8, _themes.Count * 2);
                }
                _themes.Add(theme);
            }
        }
    }

    /// <summary>A property that follows a resource: FerroUI finds it and hears when it is another one.</summary>
    internal sealed class ResourceExpression : BindingExpressionBase
    {
        private long _number;

        public ResourceExpression(AvaloniaObject target, AvaloniaProperty property, (object, object?, ThemeVariant?) resource, BindingPriority priority)
        {
            (_targetProperty, _priority) = (property, priority);
            _number = NativeResources.Follow(target, property, resource, priority);
        }

        public override void Dispose()
        {
            if (System.Threading.Interlocked.Exchange(ref _number, 0) is not 0 and var number) FerroNative.Check(FerroSlots.End(number));
        }
    }

    public abstract partial class ResourceProvider : IResourceListener
    {
        private EventHandler? _ownerChanged;
        private int _watched;

        public ResourceProvider() { }
        public ResourceProvider(IResourceHost? owner) { if (owner != null) ((IResourceProvider)this).AddOwner(owner); }

        public abstract bool HasResources { get; }
        public abstract bool TryGetResource(object key, ThemeVariant? theme, out object? value);

        public IResourceHost? Owner => NativeResources.OwnerOf(this);
        public event EventHandler? OwnerChanged
        {
            add { NativeResources.Watch(this, NativeResources.Owner, ref _watched); _ownerChanged += value; }
            remove => _ownerChanged -= value;
        }

        void IResourceListener.Told(int what, int number) => _ownerChanged?.Invoke(this, EventArgs.Empty);
        protected void RaiseResourcesChanged() => NativeResources.Notify(this);

        /// <summary>FerroUI tells the owner that it has other resources, after this.</summary>
        protected virtual void OnAddOwner(IResourceHost owner) { }
        protected virtual void OnRemoveOwner(IResourceHost owner) { }
        internal void Owned(IResourceHost owner, bool isOwned) { if (isOwned) OnAddOwner(owner); else OnRemoveOwner(owner); }

        void IResourceProvider.AddOwner(IResourceHost owner) => NativeResources.AddOwner(this, owner);
        void IResourceProvider.RemoveOwner(IResourceHost owner) => NativeResources.RemoveOwner(this, owner);
    }

    public partial class ResourceDictionary
    {
        private AvaloniaList<IResourceProvider>? _merged;
        private AvaloniaDictionary<ThemeVariant, IThemeVariantProvider>? _themed;

        public ResourceDictionary() { }
        public ResourceDictionary(IResourceHost? owner) : base(owner) { }

        public sealed override bool HasResources => NativeResources.Has(this);
        public override bool TryGetResource(object key, ThemeVariant? theme, out object? value) => NativeResources.Find(this, 1, key, theme, out value);
        protected sealed override void OnAddOwner(IResourceHost owner) { }
        protected sealed override void OnRemoveOwner(IResourceHost owner) { }
        ThemeVariant? IThemeVariantProvider.Key { get; set; }

        public IList<IResourceProvider> MergedDictionaries
        {
            get
            {
                if (_merged is not null) return _merged;
                _merged = new() { ResetBehavior = ResetBehavior.Remove };
                _merged.CollectionChanged += (_, e) => NativeResources.Change(this, e);
                return _merged;
            }
        }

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

        public void Add(object key, object? value) => Add(key, value, isShared: true);
        public void AddDeferred(object key, Func<IServiceProvider, object> factory) => Add(key, factory, isShared: true);
        public void AddDeferred(object key, IDeferredContent deferredContent) => Add(key, deferredContent, isShared: true);
        public void AddNotSharedDeferred(object key, IDeferredContent deferredContent) => Add(key, deferredContent, isShared: false);
        private void Add(object key, object? value, bool isShared)
        {
            if (!NativeResources.Put(this, key, value, isNew: true, isShared)) throw new ArgumentException($"An item with the same key has already been added. Key: {key}");
        }

        public void SetItems(IEnumerable<KeyValuePair<object, object>> values) { foreach (var (key, value) in values) this[key] = value; }
        public void EnsureCapacity(int capacity) { }
        public void Clear() => NativeResources.Ask(this, 2);
        public bool ContainsKey(object key) => NativeResources.Ask(this, 0, key ?? throw new ArgumentNullException(nameof(key))) != 0;
        public bool Remove(object key) => NativeResources.Ask(this, 1, key ?? throw new ArgumentNullException(nameof(key))) != 0;
        public bool TryGetValue(object key, out object? value) => NativeResources.Find(this, 0, key, null, out value);

        public IEnumerator<KeyValuePair<object, object?>> GetEnumerator() => NativeResources.KeysOf(this).Select(key => new KeyValuePair<object, object?>(key, this[key])).GetEnumerator();
        IEnumerator IEnumerable.GetEnumerator() => GetEnumerator();
        bool ICollection<KeyValuePair<object, object?>>.IsReadOnly => false;
        void ICollection<KeyValuePair<object, object?>>.Add(KeyValuePair<object, object?> item) => Add(item.Key, item.Value);
        bool ICollection<KeyValuePair<object, object?>>.Contains(KeyValuePair<object, object?> item) => TryGetValue(item.Key, out var value) && Equals(value, item.Value);
        void ICollection<KeyValuePair<object, object?>>.CopyTo(KeyValuePair<object, object?>[] array, int arrayIndex) { foreach (var item in this) array[arrayIndex++] = item; }
        bool ICollection<KeyValuePair<object, object?>>.Remove(KeyValuePair<object, object?> item) => ((ICollection<KeyValuePair<object, object?>>)this).Contains(item) && Remove(item.Key);
    }
}

namespace Avalonia.Styling
{
    using Avalonia.Controls;

    public sealed partial class ThemeVariant
    {
        private static readonly Dictionary<int, ThemeVariant> s_known = new();
        private int _number;

        public static ThemeVariant Default { get; } = new("Default", 1);
        public static ThemeVariant Light { get; } = new("Light", 2);
        public static ThemeVariant Dark { get; } = new("Dark", 3);

        private ThemeVariant(string key, int number) => (Key, s_known[_number = number]) = (key, this);

        public ThemeVariant(object key, ThemeVariant? inheritVariant)
        {
            Key = key ?? throw new ArgumentNullException(nameof(key));
            InheritVariant = inheritVariant == Default ? throw new ArgumentException("Inheriting default theme variant is not supported.", nameof(inheritVariant)) : inheritVariant;
        }

        /// <summary>The number FerroUI has for the variant.</summary>
        internal int Number
        {
            get
            {
                if (_number == 0) s_known.TryAdd(_number = NativeResources.NumberOf(this), this);
                return _number;
            }
        }

        internal static ThemeVariant? Of(int number) => number == 0 ? null : s_known.TryGetValue(number, out var known) ? known : s_known[number] = NativeResources.VariantOf(number);

        public object Key { get; }
        public ThemeVariant? InheritVariant { get; }
        public bool Equals(ThemeVariant? other) => other is not null && Equals(Key, other.Key);
        public override bool Equals(object? obj) => obj is ThemeVariant variant && Equals(variant);
        public override int GetHashCode() => Key.GetHashCode();
        public override string ToString() => Key.ToString() ?? "";
        public static bool operator ==(ThemeVariant? left, ThemeVariant? right) => Equals(left, right);
        public static bool operator !=(ThemeVariant? left, ThemeVariant? right) => !Equals(left, right);
    }
}
