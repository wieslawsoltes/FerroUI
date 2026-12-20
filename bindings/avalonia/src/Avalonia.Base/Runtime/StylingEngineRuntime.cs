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
        private sealed class Holder : AvaloniaObject { }
        internal static readonly AvaloniaObject Values = new Holder();

        static NativeStyles()
        {
            var calls = new StyleCalls { Setters = &Setters, Build = &Build, Apply = &Apply, Equal = &AreEqual };
            FerroImports.StyleCalls(&calls);
        }

        internal static void Start() { }

        /// <summary>The place of an object that is asked about, for as long as FerroUI has it.</summary>
        internal static FerroObjectForm Keep(object value) => Values.KeepValue(value);

        /// <summary>What a style refuses is an operation that is not valid, with the text of FerroUI.</summary>
        internal static void Check(int status) { if (status != 0) FerroBound.ThrowOperation(status); }

        private static object? Of(FerroObjectForm* form) => default(FerroHeld).Read(in *form, 0);
        private static object? Of(void* data) => GCHandle.FromIntPtr((nint)data).Target;

        internal static Selector PropertyEquals(Selector? previous, AvaloniaProperty property, object? value)
        {
            ArgumentNullException.ThrowIfNull(property);
            ulong* room = stackalloc ulong[4];
            uint kind = property.WriteGiven(Values, value, room);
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
                if (Of(data) is StyledElement target && Of(what) is Setter setter) setter.ApplyTo(target, hasActivator: on != 0);
            }
            catch (Exception e) { FerroElementBridge.Failed(e); }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static byte AreEqual(FerroObjectForm* one, FerroObjectForm* other, void* data, int property)
        {
            try { return Equals(property == 0 ? Of(one) : (Of(data) as AvaloniaObject)?.GetValue(AvaloniaProperty.OfNumber(property)), Of(other)) ? (byte)1 : (byte)0; }
            catch (Exception e) { FerroElementBridge.Failed(e); return 0; }
        }

        /// <summary>The style of FerroUI for one of any class: what another <see cref="IStyle"/> has loaded is in one of its own.</summary>
        internal static ulong HandleOf(IStyle style) => style is AvaloniaObject known ? known.FerroHandle : s_others.GetValue(style, static other => StandIn(other)).FerroHandle;
        private static readonly ConditionalWeakTable<IStyle, Styles> s_others = new();
        private static Styles StandIn(IStyle other)
        {
            Styles styles = [.. other.Children ?? []];
            // One of an application answers for its resources itself. What one of this package includes does that.
            if (other is IResourceProvider provider && !OwnAssemblies.Contains(other.GetType())) styles.Resources.MergedDictionaries.Add(NativeResources.StandIn(provider));
            return styles;
        }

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
            if (Value is BindingBase { Resource: { } resource }) { form->What = 5; form->Value = NativeResources.ReferenceTo(property, resource); }
            else if (Value is BindingBase) { FerroBindingExpression.Start(); form->What = 1; Put(Value); }
            else if (Value is ITemplate template && (property.PropertyType == typeof(object) || !property.PropertyType.IsInstanceOfType(template))) { form->What = 2; Put(Value); }
            else
            {
                try { form->Kind = property.WriteGiven(style, Value, &form->Value); }
                catch (ArgumentException e) { throw new InvalidCastException($"Setter value '{Value ?? "(null)"}' is not a valid value for property '{property}'.", e); }
            }

            // One object for both properties, where FerroUI has another one beside it.
            if (form->What == 0 && form->Kind == FerroSlots.Object && property.NeedsSync && (form->Third = Media.NativeMedia.HandleOf(Value)) is var native && (native != 0 || Value is null)) form->Fourth = 1;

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

    public abstract partial class StyleBase : IResourceListener
    {
        private readonly AvaloniaList<IStyle> _children;
        private readonly AvaloniaList<SetterBase> _setters = new();
        private readonly AvaloniaList<IAnimation> _animations = new();
        private bool _isGiven;
        private IResourceDictionary? _resources;
        private EventHandler? _ownerChanged;
        private int _watched;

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
                if (_animations.Count > 0) NativeAnimations.Start();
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
            foreach (var item in e.OldItems ?? Array.Empty<object>()) if (item is StyleBase left && ReferenceEquals(left.Parent, this)) left.Parent = null;
            foreach (var item in e.NewItems ?? Array.Empty<object>()) if (item is StyleBase come) come.Parent = this;
        }

        public IList<IAnimation> Animations => _animations;
        public IList<IStyle> Children => _children;
        IReadOnlyList<IStyle> IStyle.Children => _children;
        public IStyle? Parent { get; private set; }
        public IList<SetterBase> Setters => _setters;

        public IResourceDictionary Resources
        {
            get => _resources ??= NativeResources.Give<IResourceDictionary>(this, new ResourceDictionary());
            set { if (!ReferenceEquals(_resources, value)) _resources = NativeResources.Give(this, value); }
        }

        public IResourceHost? Owner => NativeResources.OwnerOf(this);
        public event EventHandler? OwnerChanged
        {
            add { NativeResources.Watch(this, NativeResources.Owner, ref _watched); _ownerChanged += value; }
            remove => _ownerChanged -= value;
        }

        void IResourceListener.Told(int what, int number) => _ownerChanged?.Invoke(this, EventArgs.Empty);
        bool IResourceNode.HasResources => NativeResources.Has(this);
        public bool TryGetResource(object key, ThemeVariant? themeVariant, out object? result) => NativeResources.Find(this, 1, key, themeVariant, out result);
        void IResourceProvider.AddOwner(IResourceHost owner) => NativeResources.AddOwner(this, owner);
        void IResourceProvider.RemoveOwner(IResourceHost owner) => NativeResources.RemoveOwner(this, owner);

        public void Add(SetterBase setter) => _setters.Add(setter);
        public void Add(IStyle style) => _children.Add(style);

        void IAddChild.AddChild(object child)
        {
            if (child is SetterBase sb) _setters.Add(sb);
            else if (child is IStyle st) _children.Add(st);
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

    public partial class Styles : IResourceListener
    {
        private readonly AvaloniaList<IStyle> _items = new() { ResetBehavior = ResetBehavior.Remove };
        private IResourceDictionary? _resources;
        private EventHandler? _ownerChanged;
        private int _watched;

        public Styles() => _items.CollectionChanged += OnItemsChanged;
        public Styles(IResourceHost? owner) : this() { if (owner != null) ((IResourceProvider)this).AddOwner(owner); }

        private void OnItemsChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            NativeStyles.Change(this, e);
            if (Owner is IStyleHost host)
            {
                if (e.OldItems is { Count: > 0 } removed) host.StylesRemoved(removed.Cast<IStyle>().ToArray());
                if (e.NewItems is { Count: > 0 } added) host.StylesAdded(added.Cast<IStyle>().ToArray());
            }
            CollectionChanged?.Invoke(this, e);
        }

        public event NotifyCollectionChangedEventHandler? CollectionChanged;

        public int Count => _items.Count;
        bool ICollection<IStyle>.IsReadOnly => false;
        IReadOnlyList<IStyle> IStyle.Children => _items;

        public IResourceDictionary Resources
        {
            get => _resources ??= NativeResources.Give<IResourceDictionary>(this, new ResourceDictionary());
            set { if (!ReferenceEquals(_resources, value)) _resources = NativeResources.Give(this, value); }
        }

        public IResourceHost? Owner => NativeResources.OwnerOf(this);
        public event EventHandler? OwnerChanged
        {
            add { NativeResources.Watch(this, NativeResources.Owner, ref _watched); _ownerChanged += value; }
            remove => _ownerChanged -= value;
        }

        void IResourceListener.Told(int what, int number) => _ownerChanged?.Invoke(this, EventArgs.Empty);
        bool IResourceNode.HasResources => NativeResources.Has(this);
        public bool TryGetResource(object key, ThemeVariant? theme, out object? value) => NativeResources.Find(this, 1, key, theme, out value);
        void IResourceProvider.AddOwner(IResourceHost owner) => NativeResources.AddOwner(this, owner);
        void IResourceProvider.RemoveOwner(IResourceHost owner) => NativeResources.RemoveOwner(this, owner);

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
