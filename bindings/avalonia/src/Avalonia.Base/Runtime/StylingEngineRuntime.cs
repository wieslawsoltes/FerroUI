#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Threading;
using Avalonia.Animation;
using Avalonia.Collections;
using Avalonia.Controls;
using Avalonia.Data;
using Avalonia.Interactivity;
using Avalonia.LogicalTree;
using Avalonia.Metadata;
using Avalonia.Styling;
using FerroUI.Avalonia.Interop;
using FerroAbi = FerroUI.Abi.Avalonia_Base.FerroAbi;

namespace Avalonia.Controls
{
    public readonly partial struct ResourcesChangedEventArgs
    {
        private static int s_nextSequence;

        internal static readonly ResourcesChangedEventArgs Empty = new(0);

        public ResourcesChangedEventArgs(int SequenceNumber)
        {
            this.SequenceNumber = SequenceNumber;
        }

        public int SequenceNumber { get; init; }

        public static ResourcesChangedEventArgs Create() => new(Interlocked.Increment(ref s_nextSequence));

        public void Deconstruct(out int SequenceNumber) => SequenceNumber = this.SequenceNumber;

        public bool Equals(ResourcesChangedEventArgs other) => SequenceNumber == other.SequenceNumber;
        public override bool Equals(object? obj) => obj is ResourcesChangedEventArgs other && Equals(other);
        public override int GetHashCode() => SequenceNumber.GetHashCode();
        public override string ToString() => $"ResourcesChangedEventArgs {{ SequenceNumber = {SequenceNumber} }}";
        public static bool operator ==(ResourcesChangedEventArgs left, ResourcesChangedEventArgs right) => left.Equals(right);
        public static bool operator !=(ResourcesChangedEventArgs left, ResourcesChangedEventArgs right) => !left.Equals(right);
    }

    public abstract partial class ResourceProvider
    {
        private protected override bool IsCounterpart => false;
        private List<IResourceHost>? _owners;

        public ResourceProvider() { }

        public ResourceProvider(IResourceHost? owner)
        {
            if (owner != null)
                ((IResourceProvider)this).AddOwner(owner);
        }

        public abstract bool HasResources { get; }

        public IResourceHost? Owner => _owners != null && _owners.Count > 0 ? _owners[0] : null;

        internal IReadOnlyList<IResourceHost> Owners => (IReadOnlyList<IResourceHost>?)_owners ?? Array.Empty<IResourceHost>();

        public event EventHandler? OwnerChanged;

        protected virtual void OnAddOwner(IResourceHost owner) { }
        protected virtual void OnRemoveOwner(IResourceHost owner) { }

        protected void RaiseResourcesChanged()
        {
            if (_owners == null || _owners.Count == 0) return;
            var args = ResourcesChangedEventArgs.Create();
            var snapshot = _owners.ToArray();
            for (int i = 0; i < snapshot.Length; i++)
                snapshot[i].NotifyHostedResourcesChanged(args);
        }

        public abstract bool TryGetResource(object key, ThemeVariant? theme, out object? value);

        void IResourceProvider.AddOwner(IResourceHost owner)
        {
            if (owner is null) throw new ArgumentNullException(nameof(owner));
            _owners ??= new List<IResourceHost>(1);
            if (_owners.Contains(owner)) return;
            _owners.Add(owner);
            OnAddOwner(owner);
            OwnerChanged?.Invoke(this, EventArgs.Empty);
            if (HasResources)
                owner.NotifyHostedResourcesChanged(ResourcesChangedEventArgs.Create());
        }

        void IResourceProvider.RemoveOwner(IResourceHost owner)
        {
            if (owner is null) throw new ArgumentNullException(nameof(owner));
            if (_owners == null || !_owners.Remove(owner)) return;
            OnRemoveOwner(owner);
            OwnerChanged?.Invoke(this, EventArgs.Empty);
            if (HasResources)
                owner.NotifyHostedResourcesChanged(ResourcesChangedEventArgs.Create());
        }
    }

    public partial class ResourceDictionary
    {
        private readonly Dictionary<object, object?> _inner = new();
        private object? _building;

        /// <summary>A value that is built when it is first asked for, or at every time that it is.</summary>
        private sealed class Later(IDeferredContent? content, Func<IServiceProvider?, object?>? factory, bool shared)
        {
            public bool Shared => shared;
            public object? Build()
            {
                var built = content != null ? content.Build(null) : factory!(null);
                return built is Templates.ITemplateResult result ? result.Result : built;
            }
        }
        private readonly AvaloniaList<IResourceProvider> _merged;
        private readonly ThemeDictionaryMap _themeDicts;
        private ThemeVariant? _themeKey;

        public ResourceDictionary()
        {
            _merged = CreateMergedList();
            _themeDicts = new ThemeDictionaryMap(this);
        }

        public ResourceDictionary(IResourceHost? owner)
        {
            _merged = CreateMergedList();
            _themeDicts = new ThemeDictionaryMap(this);
            if (owner != null)
                ((IResourceProvider)this).AddOwner(owner);
        }

        private AvaloniaList<IResourceProvider> CreateMergedList()
        {
            var list = new AvaloniaList<IResourceProvider> { ResetBehavior = ResetBehavior.Remove };
            list.CollectionChanged += OnMergedDictionariesChanged;
            return list;
        }

        private void OnMergedDictionariesChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            var owners = Owners;
            if (e.OldItems != null)
            {
                foreach (var item in e.OldItems)
                {
                    if (item is IResourceProvider rp)
                    {
                        for (int i = 0; i < owners.Count; i++)
                            rp.RemoveOwner(owners[i]);
                    }
                }
            }
            if (e.NewItems != null)
            {
                foreach (var item in e.NewItems)
                {
                    if (item is IResourceProvider rp)
                    {
                        for (int i = 0; i < owners.Count; i++)
                            rp.AddOwner(owners[i]);
                    }
                }
            }
        }

        public sealed override bool HasResources
        {
            get
            {
                if (_inner.Count > 0) return true;
                if (_merged != null)
                {
                    for (int i = 0; i < _merged.Count; i++)
                        if (_merged[i].HasResources) return true;
                }
                if (_themeDicts != null)
                {
                    foreach (var td in _themeDicts.Values)
                        if (td.HasResources) return true;
                }
                return false;
            }
        }

        public int Count => _inner.Count;
        public ICollection<object> Keys => _inner.Keys;
        public ICollection<object?> Values => _inner.Values;
        public IList<IResourceProvider> MergedDictionaries => _merged;
        public IDictionary<ThemeVariant, IThemeVariantProvider> ThemeDictionaries => _themeDicts;

        public object? this[object key]
        {
            get
            {
                if (key is null) throw new ArgumentNullException(nameof(key));
                if (TryGetValue(key, out var v)) return v;
                return null;
            }
            set
            {
                if (key is null) throw new ArgumentNullException(nameof(key));
                _inner[key] = Entry(value);
                RaiseResourcesChanged();
            }
        }

        public void Add(object key, object? value)
        {
            if (key is null) throw new ArgumentNullException(nameof(key));
            _inner.Add(key, Entry(value));
            RaiseResourcesChanged();
        }

        private static object? Entry(object? value) => value is IDeferredContent content ? new Later(content, null, true) : value;

        public void AddDeferred(object key, Func<IServiceProvider, object> factory)
        {
            if (key is null) throw new ArgumentNullException(nameof(key));
            if (factory is null) throw new ArgumentNullException(nameof(factory));
            Add(key, new Later(null, factory!, true));
        }

        public void AddDeferred(object key, IDeferredContent deferredContent)
        {
            if (key is null) throw new ArgumentNullException(nameof(key));
            if (deferredContent is null) throw new ArgumentNullException(nameof(deferredContent));
            Add(key, new Later(deferredContent, null, true));
        }

        public void AddNotSharedDeferred(object key, IDeferredContent deferredContent)
        {
            if (key is null) throw new ArgumentNullException(nameof(key));
            if (deferredContent is null) throw new ArgumentNullException(nameof(deferredContent));
            Add(key, new Later(deferredContent, null, false));
        }

        public void EnsureCapacity(int capacity) => _inner.EnsureCapacity(capacity);

        public void SetItems(IEnumerable<KeyValuePair<object, object>> values)
        {
            if (values is null) throw new ArgumentNullException(nameof(values));
            bool changed = false;
            foreach (var kv in values)
            {
                _inner[kv.Key] = Entry(kv.Value);
                changed = true;
            }
            if (changed) RaiseResourcesChanged();
        }

        public void Clear()
        {
            if (_inner.Count == 0) return;
            _inner.Clear();
            RaiseResourcesChanged();
        }

        public bool ContainsKey(object key)
        {
            if (key is null) throw new ArgumentNullException(nameof(key));
            return _inner.ContainsKey(key);
        }

        public bool Remove(object key)
        {
            if (key is null) throw new ArgumentNullException(nameof(key));
            bool removed = _inner.Remove(key);
            if (removed) RaiseResourcesChanged();
            return removed;
        }

        public bool TryGetValue(object key, out object? value)
        {
            if (key is null) throw new ArgumentNullException(nameof(key));
            if (!_inner.TryGetValue(key, out value)) return false;
            if (value is not Later later) return true;
            value = null;
            // What is built may ask for the same key, which it redefines.
            if (Equals(_building, key)) return false;
            var outer = _building;
            _building = key;
            try { value = later.Build(); }
            finally { _building = outer; }
            if (later.Shared) _inner[key] = value;
            return true;
        }

        public IEnumerator<KeyValuePair<object, object?>> GetEnumerator() => _inner.GetEnumerator();
        IEnumerator IEnumerable.GetEnumerator() => _inner.GetEnumerator();

        bool ICollection<KeyValuePair<object, object?>>.IsReadOnly => false;
        void ICollection<KeyValuePair<object, object?>>.Add(KeyValuePair<object, object?> item) => Add(item.Key, item.Value);
        bool ICollection<KeyValuePair<object, object?>>.Contains(KeyValuePair<object, object?> item) => _inner.TryGetValue(item.Key, out var v) && Equals(v, item.Value);
        void ICollection<KeyValuePair<object, object?>>.CopyTo(KeyValuePair<object, object?>[] array, int arrayIndex) => ((ICollection<KeyValuePair<object, object?>>)_inner).CopyTo(array, arrayIndex);
        bool ICollection<KeyValuePair<object, object?>>.Remove(KeyValuePair<object, object?> item) => ((ICollection<KeyValuePair<object, object?>>)_inner).Contains(item) && Remove(item.Key);

        ThemeVariant? IThemeVariantProvider.Key { get => _themeKey; set => _themeKey = value; }

        protected sealed override void OnAddOwner(IResourceHost owner)
        {
            for (int i = 0; i < _merged.Count; i++)
                _merged[i].AddOwner(owner);
            foreach (var td in _themeDicts.Values)
                td.AddOwner(owner);
        }

        protected sealed override void OnRemoveOwner(IResourceHost owner)
        {
            for (int i = 0; i < _merged.Count; i++)
                _merged[i].RemoveOwner(owner);
            foreach (var td in _themeDicts.Values)
                td.RemoveOwner(owner);
        }

        public override bool TryGetResource(object key, ThemeVariant? theme, out object? value)
        {
            if (key is null) { value = null; return false; }

            if (_themeDicts.Count > 0)
            {
                var cur = theme ?? ThemeVariant.Default;
                while (cur != null)
                {
                    if (_themeDicts.TryGetValue(cur, out var tvp) && tvp.TryGetResource(key, theme, out value))
                        return true;
                    cur = cur.InheritVariant;
                }
                if (_themeDicts.TryGetValue(ThemeVariant.Default, out var defTvp) && defTvp.TryGetResource(key, theme, out value))
                    return true;
            }

            if (TryGetValue(key, out value))
                return true;

            for (int i = _merged.Count - 1; i >= 0; i--)
            {
                if (_merged[i].TryGetResource(key, theme, out value))
                    return true;
            }

            value = null;
            return false;
        }

        private sealed class ThemeDictionaryMap(ResourceDictionary parent) : IDictionary<ThemeVariant, IThemeVariantProvider>
        {
            private readonly Dictionary<ThemeVariant, IThemeVariantProvider> _map = new();

            private void AttachOwners(IThemeVariantProvider provider)
            {
                var owners = parent.Owners;
                for (int i = 0; i < owners.Count; i++)
                    provider.AddOwner(owners[i]);
            }

            private void DetachOwners(IThemeVariantProvider provider)
            {
                var owners = parent.Owners;
                for (int i = 0; i < owners.Count; i++)
                    provider.RemoveOwner(owners[i]);
            }

            public IThemeVariantProvider this[ThemeVariant key]
            {
                get => _map[key];
                set
                {
                    if (_map.TryGetValue(key, out var old)) DetachOwners(old);
                    _map[key] = value;
                    if (value != null) { value.Key = key; AttachOwners(value); }
                }
            }

            public ICollection<ThemeVariant> Keys => _map.Keys;
            public ICollection<IThemeVariantProvider> Values => _map.Values;
            public int Count => _map.Count;
            public bool IsReadOnly => false;

            public void Add(ThemeVariant key, IThemeVariantProvider value)
            {
                _map.Add(key, value);
                if (value != null) { value.Key = key; AttachOwners(value); }
            }

            public void Add(KeyValuePair<ThemeVariant, IThemeVariantProvider> item) => Add(item.Key, item.Value);

            public void Clear()
            {
                var vals = _map.Values.ToArray();
                _map.Clear();
                foreach (var v in vals) DetachOwners(v);
            }

            public bool Contains(KeyValuePair<ThemeVariant, IThemeVariantProvider> item) => ((ICollection<KeyValuePair<ThemeVariant, IThemeVariantProvider>>)_map).Contains(item);
            public bool ContainsKey(ThemeVariant key) => _map.ContainsKey(key);
            public void CopyTo(KeyValuePair<ThemeVariant, IThemeVariantProvider>[] array, int arrayIndex) => ((ICollection<KeyValuePair<ThemeVariant, IThemeVariantProvider>>)_map).CopyTo(array, arrayIndex);
            public IEnumerator<KeyValuePair<ThemeVariant, IThemeVariantProvider>> GetEnumerator() => _map.GetEnumerator();
            IEnumerator IEnumerable.GetEnumerator() => _map.GetEnumerator();

            public bool Remove(ThemeVariant key)
            {
                if (_map.Remove(key, out var old))
                {
                    DetachOwners(old);
                    return true;
                }
                return false;
            }

            public bool Remove(KeyValuePair<ThemeVariant, IThemeVariantProvider> item) => Remove(item.Key);
            public bool TryGetValue(ThemeVariant key, out IThemeVariantProvider value) => _map.TryGetValue(key, out value!);
        }
    }
}

namespace Avalonia.Styling
{
    /// <summary>A selector of FerroUI.</summary>
    public abstract partial class Selector
    {
        internal static Selector Of(ulong handle) => new Known(handle);
        internal unsafe Type? TargetType => FerroClasses.ClassOf((nint)FerroImports.SelectorTarget(FerroHandle));
        public override string ToString() => ToString(null);
        public abstract string ToString(Style? owner);

        private sealed unsafe class Known(ulong handle) : Selector(handle)
        {
            public override string ToString(Style? owner)
            {
                byte* room = stackalloc byte[256];
                var text = new FerroBound.Text(room, 256);
                int status;
                do status = FerroAbi.ferro_selector_to_string_with_owner(FerroHandle, owner?.FerroHandle ?? 0, text.Room, text.Size, text.Length); while (text.Grow(status));
                FerroAbi.Check(status);
                return text.Take();
            }
        }
    }

    /// <summary>What FerroUI asks .NET for its styles (<c>managed_styles.rs</c>).</summary>
    internal static unsafe class NativeStyles
    {
        /// <summary>Keeps the values of selectors, which FerroUI gives back when it drops them.</summary>
        private sealed class Values : AvaloniaObject { }
        private static readonly Values s_values = new();

        static NativeStyles()
        {
            var calls = new StyleCalls { Setters = &Setters, Build = &Build, Apply = &Apply, Equal = &AreEqual, Find = &Find };
            FerroImports.StyleCalls(&calls);
        }

        internal static void Start() { }

        /// <summary>What a style refuses is an operation that is not valid, with the text of FerroUI.</summary>
        internal static void Check(int status) { if (status != 0) FerroBound.ThrowOperation(status); }

        private static object? Of(FerroObjectForm* form) => default(FerroHeld).Read(in *form, 0);
        private static object? Of(void* data) => GCHandle.FromIntPtr((nint)data).Target;

        internal static Selector PropertyEquals(Selector? previous, AvaloniaProperty property, object? value)
        {
            ArgumentNullException.ThrowIfNull(property);
            ulong* room = stackalloc ulong[4];
            uint kind = property.WriteGiven(s_values, value, room);
            int number = property.IsDirect ? property.Id : 0;
            fixed (byte* text = FerroBound.Utf8(value?.ToString(), stackalloc byte[128], out long length))
                return Selector.Of(FerroImports.SelectorProperty(previous?.FerroHandle ?? 0, (void*)property.Watched, kind, room, text, (int)length, number));
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static byte Setters(void* data, void* style)
        {
            try { (Of(data) as StyleBase)?.Give(style); return 1; }
            catch (Exception e) { FerroElementBridge.Failed(e); return 0; }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void Build(FerroObjectForm* template, void* data, int property, void* built)
        {
            try
            {
                if (Of(template) is not ITemplate known || Of(data) is not AvaloniaObject target) return;
                var (of, value) = (AvaloniaProperty.OfNumber(property), known.Build());
                // An element is kept by who has it as a child, and here as long as a stronger value hides it.
                if (of.IsElement) target.KeepValue(value);
                of.WriteGiven(target, value, built);
            }
            catch (Exception e) { FerroElementBridge.Failed(e); }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void Apply(FerroObjectForm* what, void* data, byte on)
        {
            try
            {
                if (Of(data) is not StyledElement target) return;
                if (Of(what) is Setter setter) setter.ApplyTo(target, hasActivator: on != 0);
                else if (Of(what) is Animation.Animation animation) animation.Run(target, on != 0);
            }
            catch (Exception e) { FerroElementBridge.Failed(e); }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static byte AreEqual(FerroObjectForm* one, FerroObjectForm* other, void* data, int property)
        {
            try { return Equals(property == 0 ? Of(one) : (Of(data) as AvaloniaObject)?.GetValue(AvaloniaProperty.OfNumber(property)), Of(other)) ? (byte)1 : (byte)0; }
            catch (Exception e) { FerroElementBridge.Failed(e); return 0; }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static byte Find(void* data, ResourceQuestion* question, FoundResource* found)
        {
            try
            {
                if (Of(data) is not IResourceNode host) return 0;
                object? key = question->Class != null ? FerroClasses.ClassOf((nint)question->Class) : System.Text.Encoding.UTF8.GetString(question->Text, (int)question->Length);
                var variant = question->Variant == null ? null : ThemeVariant.Named(System.Text.Encoding.UTF8.GetString(question->Variant, (int)question->VariantLength));
                if (key is null || !host.TryGetResource(key, variant, out var value)) return 0;
                if (value is ControlTheme theme) s_found.GetOrCreateValue(host).Add(theme);
                return Write(value, found) ? (byte)1 : (byte)2;
            }
            catch (Exception e) { FerroElementBridge.Failed(e); return 3; }
        }

        private static readonly ConditionalWeakTable<IResourceNode, Found> s_found = new();

        /// <summary>The themes FerroUI found at a host. Their brushes and templates are theirs, so the host keeps them as long as FerroUI uses them:
        /// a dictionary does not when a theme is made anew for each question, or was taken out.</summary>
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

        /// <summary>Writes a resource as FerroUI has it: a number, a struct, or an object of FerroUI.</summary>
        private static bool Write(object? value, FoundResource* found)
        {
            (long kind, bool known) = value switch
            {
                double number => (2, Put(found, number)), bool state => (3, Put(found, state)), int number => (4, Put(found, number)),
                Thickness sides => (5, Put(found, sides)), CornerRadius corners => (6, Put(found, corners)), Rect rect => (7, Put(found, rect)),
                Point point => (8, Put(found, point)), Size size => (9, Put(found, size)), Vector vector => (10, Put(found, vector)), Media.Color color => (11, Put(found, color)),
                _ => (0L, Media.NativeMedia.HandleOf(value) is not 0 and var handle && Put(found, handle)),
            };
            found->Kind = kind;
            return known;
        }

        private static bool Put<T>(FoundResource* found, T value) where T : unmanaged { *(T*)&found->Value = value; return true; }

        /// <summary>The style of FerroUI for one of any class: what another <see cref="IStyle"/> has loaded is in one of its own.</summary>
        internal static ulong HandleOf(IStyle style) => style is AvaloniaObject known ? known.FerroHandle : s_others.GetValue(style, static other => [.. other.Children ?? []]).FerroHandle;
        private static readonly ConditionalWeakTable<IStyle, Styles> s_others = new();

        /// <summary>Tells FerroUI a change of a list of styles.</summary>
        internal static void Change(AvaloniaObject owner, NotifyCollectionChangedEventArgs e)
        {
            int removed = e.OldItems?.Count ?? 0, added = e.NewItems?.Count ?? 0;
            if (removed > 0) Check(FerroImports.StylesChange((void*)owner.NativeAddress, e.OldStartingIndex, removed, null, 0));
            if (added == 0) return;
            var handles = new ulong[added];
            for (int i = 0; i < added; i++) handles[i] = HandleOf((IStyle)e.NewItems![i]!);
            fixed (ulong* first = handles) Check(FerroImports.StylesChange((void*)owner.NativeAddress, e.NewStartingIndex, 0, first, added));
        }
    }

    public partial class Setter
    {
        private object? _value;

        public Setter() { }
        public Setter(AvaloniaProperty property, object? value) { Property = property; Value = value; }

        public AvaloniaProperty? Property { get; set { field = value; Changed(); } }

        /// <summary>The styles FerroUI has this setter from: the next element they match gets what it is then.</summary>
        internal List<StyleBase>? Givers;
        private void Changed()
        {
            if (Givers is null) return;
            foreach (var style in Givers.ToArray()) style.SettersChanged();
        }

        [global::Avalonia.Metadata.Content]
        [global::Avalonia.Data.AssignBinding]
        [global::Avalonia.Metadata.DependsOn("Property")]
        public object? Value
        {
            get => _value;
            set
            {
                _value = value is StyledElement ? throw new InvalidOperationException("Cannot assign a control to Setter.Value. Wrap the control in a <Template>.") : value;
                Changed();
            }
        }

        public override string ToString() => $"Setter: {Property} = {Value}";

        /// <summary>Writes the setter as FerroUI takes it. The style keeps its objects.</summary>
        internal unsafe void WriteTo(StyleBase style, SetterForm* form)
        {
            var property = Property ?? throw new InvalidOperationException("Setter.Property must be set.");
            *form = default;
            if (property.IsDirect) { form->What = 3; Put(this); return; }
            form->Property = (void*)property.Slot.Address;
            if (Value is BindingBase)
            {
                FerroBindingExpression.Start();
                form->What = 1;
                Put(Value);
            }
            else if (Value is ITemplate template && (property.PropertyType == typeof(object) || !property.PropertyType.IsInstanceOfType(template))) { form->What = 2; Put(Value); }
            else
            {
                try { form->Kind = property.WriteGiven(style, Value, &form->Value); }
                catch (ArgumentException e) { throw new InvalidCastException($"Setter value '{Value ?? "(null)"}' is not a valid value for property '{property}'.", e); }
            }

            void Put(object value) => *(FerroObjectForm*)&form->Value = style.KeepValue(value);
        }

        /// <summary>Gives an element the value of a property that .NET keeps.</summary>
        internal void ApplyTo(StyledElement target, bool hasActivator)
        {
            if (hasActivator) throw new InvalidOperationException($"Cannot set direct property '{Property}' in a style with an activator.");
            if (Value is BindingBase binding) target.Bind(Property!, binding);
            else target.SetValue(Property!, Value is ITemplate template ? template.Build() : Value);
        }
    }

    public abstract partial class StyleBase
    {
        private readonly AvaloniaList<IStyle> _children;
        private readonly AvaloniaList<SetterBase> _setters = new();
        private readonly AvaloniaList<IAnimation> _animations = new();
        private bool _isGiven;
        private IResourceDictionary? _resources;
        private IResourceHost? _owner;
        private IStyle? _parent;

        protected StyleBase()
        {
            NativeStyles.Start();
            _children = new AvaloniaList<IStyle> { ResetBehavior = ResetBehavior.Remove };
            _children.CollectionChanged += OnChildrenChanged;
            _setters.CollectionChanged += OnSettersChanged;
            _animations.CollectionChanged += OnSettersChanged;
        }

        /// <summary>FerroUI asks for the setters once; a change after that has it ask again.</summary>
        private void OnSettersChanged(object? sender, NotifyCollectionChangedEventArgs e) => SettersChanged();

        internal unsafe void SettersChanged()
        {
            if (!_isGiven) return;
            _isGiven = false;
            foreach (var setter in _setters) (setter as Setter)?.Givers?.Remove(this);
            FerroImports.StyleChanged((void*)NativeAddress);
        }

        internal unsafe void Give(void* style)
        {
            var forms = new SetterForm[_setters.Count + _animations.Count];
            fixed (SetterForm* first = forms)
            {
                int count = 0;
                foreach (var setter in _setters) if (setter is Setter known) known.WriteTo(this, first + count++);
                foreach (var animation in _animations) { *(FerroObjectForm*)&first[count].Value = KeepValue(animation); first[count++].What = 4; }
                NativeStyles.Check(FerroImports.StyleSetters(style, first, count));
            }
            foreach (var setter in _setters) if (setter is Setter known) (known.Givers ??= new(1)).Add(this);
            // Last: one that failed is asked for again.
            _isGiven = true;
        }

        private void OnChildrenChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            NativeStyles.Change(this, e);
            if (e.OldItems != null)
            {
                foreach (var item in e.OldItems)
                {
                    if (item is StyleBase sb && ReferenceEquals(sb._parent, this))
                        sb._parent = null;
                    if (item is IResourceProvider rp && _owner != null)
                        rp.RemoveOwner(_owner);
                }
            }
            if (e.NewItems != null)
            {
                foreach (var item in e.NewItems)
                {
                    if (item is StyleBase sb)
                        sb._parent = this;
                    if (item is IResourceProvider rp && _owner != null)
                        rp.AddOwner(_owner);
                }
            }
        }

        public IList<IAnimation> Animations => _animations;
        public IList<IStyle> Children => _children;
        IReadOnlyList<IStyle> IStyle.Children => _children;
        public IResourceHost? Owner => _owner;
        public IStyle? Parent { get => _parent; internal set => _parent = value; }
        public IList<SetterBase> Setters => _setters;

        public IResourceDictionary Resources
        {
            get => _resources ??= CreateResources();
            set
            {
                if (ReferenceEquals(_resources, value)) return;
                if (_resources != null && _owner != null)
                    _resources.RemoveOwner(_owner);
                _resources = value;
                if (_resources != null && _owner != null)
                    _resources.AddOwner(_owner);
            }
        }

        private ResourceDictionary CreateResources() => _owner != null ? new ResourceDictionary(_owner) : new ResourceDictionary();

        public event EventHandler? OwnerChanged;

        public void Add(SetterBase setter) => _setters.Add(setter);
        public void Add(IStyle style) => _children.Add(style);

        void IAddChild.AddChild(object child)
        {
            if (child is SetterBase sb) _setters.Add(sb);
            else if (child is IStyle st) _children.Add(st);
        }

        bool IResourceNode.HasResources
        {
            get
            {
                if (_resources != null && _resources.HasResources) return true;
                for (int i = 0; i < _children.Count; i++)
                    if (_children[i].HasResources) return true;
                return false;
            }
        }

        public bool TryGetResource(object key, ThemeVariant? themeVariant, out object? result)
        {
            if (_resources != null && _resources.TryGetResource(key, themeVariant, out result))
                return true;
            for (int i = _children.Count - 1; i >= 0; i--)
            {
                if (_children[i].TryGetResource(key, themeVariant, out result))
                    return true;
            }
            result = null;
            return false;
        }

        void IResourceProvider.AddOwner(IResourceHost owner)
        {
            if (owner is null) throw new ArgumentNullException(nameof(owner));
            if (ReferenceEquals(_owner, owner)) return;
            _owner = owner;
            _resources?.AddOwner(owner);
            for (int i = 0; i < _children.Count; i++)
            {
                if (_children[i] is IResourceProvider rp)
                    rp.AddOwner(owner);
            }
            OwnerChanged?.Invoke(this, EventArgs.Empty);
        }

        void IResourceProvider.RemoveOwner(IResourceHost owner)
        {
            if (owner is null) throw new ArgumentNullException(nameof(owner));
            if (!ReferenceEquals(_owner, owner)) return;
            _resources?.RemoveOwner(owner);
            for (int i = 0; i < _children.Count; i++)
            {
                if (_children[i] is IResourceProvider rp)
                    rp.RemoveOwner(owner);
            }
            _owner = null;
            OwnerChanged?.Invoke(this, EventArgs.Empty);
        }
    }

    public partial class Style
    {
        private Selector? _selector;

        public Style() { }
        public Style(Func<Selector?, Selector> selector) { ArgumentNullException.ThrowIfNull(selector); Selector = selector(null); }

        public unsafe Selector? Selector
        {
            get => _selector;
            set { NativeStyles.Check(FerroImports.StyleSelector((void*)NativeAddress, value?.FerroHandle ?? 0)); _selector = value; }
        }

        public override string ToString() => Selector?.ToString(this) ?? "Style";
    }

    public partial class ControlTheme
    {
        private Type? _targetType;
        private ControlTheme? _basedOn;

        public ControlTheme() { }
        public ControlTheme(Type targetType) { TargetType = targetType; }
        public Type? TargetType { get => _targetType; set { _targetType = value; Send(); } }
        public ControlTheme? BasedOn { get => _basedOn; set { _basedOn = value; Send(); } }
        private unsafe void Send() => NativeStyles.Check(FerroImports.ThemeSet((void*)NativeAddress, _targetType is null ? null : (void*)FerroClasses.Of(_targetType), _basedOn?.FerroHandle ?? 0));

        public override string ToString() => TargetType?.Name ?? "ControlTheme";
    }

    public partial class Styles
    {
        private readonly AvaloniaList<IStyle> _items;
        private IResourceDictionary? _resources;
        private IResourceHost? _owner;

        public Styles()
        {
            _items = CreateItems();
        }

        public Styles(IResourceHost? owner)
        {
            _items = CreateItems();
            if (owner != null)
                ((IResourceProvider)this).AddOwner(owner);
        }

        private AvaloniaList<IStyle> CreateItems()
        {
            var list = new AvaloniaList<IStyle> { ResetBehavior = ResetBehavior.Remove };
            list.CollectionChanged += OnItemsChanged;
            return list;
        }

        private void OnItemsChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            NativeStyles.Change(this, e);
            List<IStyle>? removed = null;
            List<IStyle>? added = null;

            if (e.OldItems != null)
            {
                removed = new List<IStyle>(e.OldItems.Count);
                foreach (var item in e.OldItems)
                {
                    if (item is IStyle s)
                    {
                        removed.Add(s);
                        if (_owner != null && s is IResourceProvider rp)
                            rp.RemoveOwner(_owner);
                    }
                }
            }

            if (e.NewItems != null)
            {
                added = new List<IStyle>(e.NewItems.Count);
                foreach (var item in e.NewItems)
                {
                    if (item is IStyle s)
                    {
                        added.Add(s);
                        if (_owner != null && s is IResourceProvider rp)
                            rp.AddOwner(_owner);
                    }
                }
            }

            if (_owner is IStyleHost host)
            {
                if (removed != null && removed.Count > 0)
                    host.StylesRemoved(removed);
                if (added != null && added.Count > 0)
                    host.StylesAdded(added);
            }

            CollectionChanged?.Invoke(this, e);
        }

        public IResourceHost? Owner => _owner;
        public event EventHandler? OwnerChanged;
        public event NotifyCollectionChangedEventHandler? CollectionChanged;

        public int Count => _items.Count;
        bool ICollection<IStyle>.IsReadOnly => false;
        IReadOnlyList<IStyle> IStyle.Children => _items;

        public IResourceDictionary Resources
        {
            get => _resources ??= (_owner != null ? new ResourceDictionary(_owner) : new ResourceDictionary());
            set
            {
                if (ReferenceEquals(_resources, value)) return;
                if (_resources != null && _owner != null)
                    _resources.RemoveOwner(_owner);
                _resources = value;
                if (_resources != null && _owner != null)
                    _resources.AddOwner(_owner);
            }
        }

        public IStyle this[int index] { get => _items[index]; set => _items[index] = value; }
        public void Add(IStyle item) => _items.Add(item);
        public void AddRange(IEnumerable<IStyle> items) => _items.AddRange(items);
        public void Clear() => _items.Clear();
        public bool Contains(IStyle item) => _items.Contains(item);
        public void CopyTo(IStyle[] array, int arrayIndex) => _items.CopyTo(array, arrayIndex);
        public int IndexOf(IStyle item) => _items.IndexOf(item);
        public void Insert(int index, IStyle item) => _items.Insert(index, item);
        public void InsertRange(int index, IEnumerable<IStyle> items) => _items.InsertRange(index, items);
        public void Move(int oldIndex, int newIndex) => _items.Move(oldIndex, newIndex);
        public void MoveRange(int oldIndex, int count, int newIndex) => _items.MoveRange(oldIndex, count, newIndex);
        public bool Remove(IStyle item) => _items.Remove(item);
        public void RemoveAll(IEnumerable<IStyle> items) => _items.RemoveAll(items);
        public void RemoveAt(int index) => _items.RemoveAt(index);
        public void RemoveRange(int index, int count) => _items.RemoveRange(index, count);
        public AvaloniaList<IStyle>.Enumerator GetEnumerator() => _items.GetEnumerator();
        IEnumerator<IStyle> IEnumerable<IStyle>.GetEnumerator() => _items.GetEnumerator();
        IEnumerator IEnumerable.GetEnumerator() => _items.GetEnumerator();

        bool IResourceNode.HasResources
        {
            get
            {
                if (_resources != null && _resources.HasResources) return true;
                for (int i = 0; i < _items.Count; i++)
                    if (_items[i].HasResources) return true;
                return false;
            }
        }

        public bool TryGetResource(object key, ThemeVariant? theme, out object? value)
        {
            if (_resources != null && _resources.TryGetResource(key, theme, out value))
                return true;
            for (int i = _items.Count - 1; i >= 0; i--)
            {
                if (_items[i].TryGetResource(key, theme, out value))
                    return true;
            }
            value = null;
            return false;
        }

        void IResourceProvider.AddOwner(IResourceHost owner)
        {
            if (owner is null) throw new ArgumentNullException(nameof(owner));
            if (ReferenceEquals(_owner, owner)) return;
            _owner = owner;
            _resources?.AddOwner(owner);
            for (int i = 0; i < _items.Count; i++)
            {
                if (_items[i] is IResourceProvider rp)
                    rp.AddOwner(owner);
            }
            OwnerChanged?.Invoke(this, EventArgs.Empty);
        }

        void IResourceProvider.RemoveOwner(IResourceHost owner)
        {
            if (owner is null) throw new ArgumentNullException(nameof(owner));
            if (!ReferenceEquals(_owner, owner)) return;
            _resources?.RemoveOwner(owner);
            for (int i = 0; i < _items.Count; i++)
            {
                if (_items[i] is IResourceProvider rp)
                    rp.RemoveOwner(owner);
            }
            _owner = null;
            OwnerChanged?.Invoke(this, EventArgs.Empty);
        }
    }
}

namespace Avalonia.Input
{
    public partial class FocusChangedEventArgs
    {
        public FocusChangedEventArgs(RoutedEvent routedEvent) : base(routedEvent) { }
        protected internal FocusChangedEventArgs() { }
    }

    public partial class InputElement
    {
        private bool _isEffectivelyEnabled = true;
        private bool _isFocused;
        private bool _isKeyboardFocusWithin;
        private List<KeyBinding>? _keyBindings { get => _extra?.KeyBindings; set => Extra.KeyBindings = value; }

        protected virtual bool IsEnabledCore => IsEnabled;

        /// <summary>FerroUI keeps the state, with the commands and the elements around this one.</summary>
        protected void UpdateIsEffectivelyEnabled() { }
    }
}
