#nullable enable
using System.Collections.Concurrent;
using System.Reflection;
using FerroAbi = FerroUI.Abi.Avalonia_Base.FerroAbi;

namespace Avalonia
{
    public partial class StyledElement : global::Avalonia.Controls.IResourceListener
    {
        /// <summary>What few elements have, none without any of it.</summary>
        private protected ElementExtra? _extra;
        private protected ElementExtra Extra => _extra ??= new();
        private IResourceDictionary? _resources { get => _extra?.Resources; set => Extra.Resources = value; }
        private Styles? _styles { get => _extra?.Styles; set => Extra.Styles = value; }
        private bool _classesWatched;
        private FerroHooks _hooks;
        private bool _isElementKnown;

        /// <summary>What there is to know of a class: what FerroUI calls it for, whether FerroUI changes properties of it, whether it hears its logical children
        /// itself, and whether it is one of this package.</summary>
        private sealed record ClassFacts(FerroHooks Hooks, bool Reports, bool HearsChildren, bool IsOwn);
        private static readonly ConcurrentDictionary<Type, ClassFacts> s_classes = new();
        /// <summary>The same by the numbers of the classes (<see cref="FerroRecord.Class"/>).</summary>
        private static ClassFacts?[] s_numbered = new ClassFacts?[256];

        private ClassFacts FactsOf()
        {
            int number = FerroChanges.ClassOf(NativeRecord);
            var numbered = s_numbered;
            if ((uint)number < (uint)numbered.Length && numbered[number] is { } known) return known;
            var type = GetType();
            if (!s_classes.TryGetValue(type, out var facts))
            {
                bool isOwn = OwnAssemblies.Contains(type);
                s_classes[type] = facts = new(OverriddenMembers(), ReportProperties(type), IsOfApplication((System.Collections.Specialized.NotifyCollectionChangedEventHandler)LogicalChildrenCollectionChanged), isOwn);
                if (!isOwn) FerroClasses.SetStyleKey(type, StyleKey);
                FerroClasses.SetHooks(type, facts.Hooks);
            }
            if (number == 0) return facts;
            // Another thread may lose an entry here, and looks into the dictionary again.
            if (number >= numbered.Length) Array.Resize(ref numbered, number * 2);
            numbered[number] = facts;
            s_numbered = numbered;
            return facts;
        }

        /// <summary>Asks this object, the first one of its class, what FerroUI calls it for: the members an application overrides, and what a class of this
        /// package needs for every object.</summary>
        private protected virtual FerroHooks OverriddenMembers()
            => (IsOfApplication((Action)OnDataContextBeginUpdate) || IsOfApplication((Action)OnDataContextEndUpdate) ? FerroHooks.DataContext : 0)
            | (IsOfApplication((Action<LogicalTreeAttachmentEventArgs>)OnAttachedToLogicalTree) || IsOfApplication((Action<LogicalTreeAttachmentEventArgs>)OnDetachedFromLogicalTree)
                || IsOfApplication((Action)OnInitialized) ? FerroHooks.Trees : 0)
            | (HearsInApplication ? FerroHooks.Places : 0) | (IsRootItself ? FerroHooks.Root : 0);

        /// <summary>The element is the root of what is below it, wherever it is: FerroUI knows that of its own.</summary>
        private protected virtual bool IsRootItself => this is ILogicalRoot;

        protected override void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            var (hooks, reports, hearsChildren, isOwn) = FactsOf();
            if (!isOwn) AvaloniaProperty.SendDefaults(this, GetType());
            if (IsMadeKnown) (_hooks, _isElementKnown) = (hooks, true);
            // One of FerroUI goes on as it was: .NET only hears of it.
            if (FerroObjects.IsTaking) hooks &= FerroHooks.Signals | FerroHooks.Trees | FerroHooks.Places;
            if (ParentProperty is { HasChangedObservers: true } || TemplatedParentProperty is { HasChangedObservers: true }) hooks |= FerroHooks.Places;
            RequestHooks(handle, hooks);
            if (hearsChildren) _ = LogicalChildren;
        }

        /// <summary>Names the properties of a class FerroUI changes itself (<c>bridge.json</c>), once for each class.</summary>
        private bool ReportProperties(Type type)
        {
            bool any = false;
            for (var owner = type; owner != null && owner != typeof(Visual); owner = owner.BaseType)
            {
                if (!OwnAssemblies.Contains(owner) || ReportedProperties.Of(owner.Name) is not { } names) continue;
                // The properties of a class are registered when one is used first, which may be after this.
                System.Runtime.CompilerServices.RuntimeHelpers.RunClassConstructor(owner.TypeHandle);
                foreach (var name in names) AvaloniaPropertyRegistry.Instance.FindRegistered(type, name)?.Report(this, owner);
                // What every element reports, its place in the tree finds; a control with values of its own is told of them
                // wherever it is.
                any |= owner != typeof(Avalonia.Input.InputElement);
            }
            return any;
        }

        /// <summary>Has FerroUI call this object for <paramref name="hooks"/>, and find it for its element.</summary>
        private protected void RequestHooks(ulong handle, FerroHooks hooks)
        {
            if (handle == 0 || (hooks & ~_hooks) == 0 && _isElementKnown) return;
            _hooks |= hooks;
            FerroElementBridge.Attach(handle, Weak, _hooks);
            if (_isElementKnown) return;
            _isElementKnown = true;
            OnElementKnown(handle);
        }

        private protected virtual void OnElementKnown(ulong handle) { }

        /// <summary>The member of the FerroUI class.</summary>
        private protected void CallElementMember(int member) => FerroElementBridge.CallMember(FerroHandle, member);

        /// <summary>The classes; the pseudo classes among them are those of FerroUI, told from the first time somebody asks.</summary>
        public Classes Classes
        {
            get
            {
                if (!_classesWatched && FerroHandle is not 0 and var handle)
                {
                    _classesWatched = true;
                    FerroElementBridge.WatchClasses(handle);
                }
                return ClassList;
            }
        }

        internal Classes ClassList => _classes ??= new Classes(this);
        protected IPseudoClasses PseudoClasses => ClassList;
        internal override void ElementClassChanged(ReadOnlySpan<byte> name, bool has) => ClassList.Adopt(string.Intern(System.Text.Encoding.UTF8.GetString(name)), has);

        public string? Name
        {
            get => _name;
            set
            {
                if (string.Equals(_name, value, StringComparison.Ordinal)) return;
                if (IsInLogicalTree && InitCount == 0)
                    throw new InvalidOperationException("Cannot set Name after control has been added to logical tree.");
                var old = _name;
                _name = value;
                unsafe { fixed (byte* text = FerroBound.Utf8(value, stackalloc byte[128], out long length)) FerroAbi.Check(FerroAbi.ferro_styled_element_set_name(FerroHandle, value is null ? (byte)0 : (byte)1, text, length)); }
                RaisePropertyChanged(NameProperty, old!, value!);
            }
        }

        public IResourceDictionary Resources
        {
            get => _resources ??= NativeResources.Give<IResourceDictionary>(this, new ResourceDictionary());
            set { if (!ReferenceEquals(_resources, value)) _resources = NativeResources.Give(this, value); }
        }

        /// <summary>The styles of the element: those FerroUI has for it.</summary>
        public Styles Styles => _styles ??= MakeStyles();
        private unsafe Styles MakeStyles()
        {
            ulong handle;
            FerroAbi.Check(FerroAbi.ferro_styled_element_styles(FerroHandle, &handle));
            return FerroObjects.Take<Styles>(handle, () => new Styles(this))!;
        }
        IStyleHost? IStyleHost.StylingParent => GetStylingParentCore();

        internal virtual IStyleHost? GetStylingParentCore()
        {
            return InheritanceParent as IStyleHost ?? Parent ?? (this as Visual)?.VisualParent as IStyleHost;
        }
        public unsafe ThemeVariant ActualThemeVariant => ThemeVariant.Of(FerroImports.VariantOf((void*)NativeAddress)) ?? ThemeVariant.Default;

        public event EventHandler? DataContextChanged
        {
            add { Hear(DataContextProperty); Extra.DataContextChanged += value; }
            remove { if (_extra != null) _extra.DataContextChanged -= value; }
        }
        public event EventHandler? ActualThemeVariantChanged
        {
            add { NativeResources.Watch(this, NativeResources.Variant, ref Extra.Watched); Extra.ActualThemeVariantChanged += value; }
            remove { if (_extra != null) _extra.ActualThemeVariantChanged -= value; }
        }
        public event EventHandler<ResourcesChangedEventArgs>? ResourcesChanged
        {
            add { NativeResources.Watch(this, NativeResources.Changed, ref Extra.Watched); Extra.ResourcesChanged += value; }
            remove { if (_extra != null) _extra.ResourcesChanged -= value; }
        }

        protected virtual void OnDataContextChanged(EventArgs e) => _extra?.DataContextChanged?.Invoke(this, e);
        internal override void ElementDataContext(bool isBegin) { if (isBegin) OnDataContextBeginUpdate(); else OnDataContextEndUpdate(); }
        internal override bool OverridesMemberFor(AvaloniaProperty property) => property == DataContextProperty && IsOfApplication((Action<EventArgs>)OnDataContextChanged);

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == DataContextProperty) OnDataContextChanged(EventArgs.Empty);
        }

        internal unsafe void AttachStyleForTest(Style style) => FerroElementBridge.Call(() => FerroImports.StyleAttach((void*)style.NativeAddress, (void*)NativeAddress));

        // FerroUI hears of them from the list.
        void IStyleHost.StylesAdded(IReadOnlyList<IStyle> styles) { }
        void IStyleHost.StylesRemoved(IReadOnlyList<IStyle> styles) { }

        bool IResourceNode.HasResources => NativeResources.Has(this);
        void IResourceHost.NotifyHostedResourcesChanged(ResourcesChangedEventArgs e) => NativeResources.Notify(this);
        void ILogical.NotifyResourcesChanged(ResourcesChangedEventArgs e) => NativeResources.Notify(this);

        void IResourceListener.Told(int what, int number)
        {
            if (what == NativeResources.Changed) _extra?.ResourcesChanged?.Invoke(this, new(number));
            else _extra?.ActualThemeVariantChanged?.Invoke(this, EventArgs.Empty);
        }

        public INameScope? FindNameScope()
        {
            for (StyledElement? cur = this; cur != null; cur = cur.Parent)
            {
                var ns = NameScope.GetNameScope(cur);
                if (ns != null) return ns;
            }
            return null;
        }

        public bool TryGetResource(object key, ThemeVariant? theme, out object? value)
        {
            value = null;
            return (_resources is not null || _styles is not null) && NativeResources.Find(this, 1, key, theme, out value);
        }
    }

    public partial class Visual
    {
        protected override void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            var hooks = (BoundsProperty is { HasChangedObservers: true } ? FerroHooks.Bounds : 0) | (VisualParentProperty is { HasChangedObservers: true } ? FerroHooks.Places : 0);
            if (hooks != 0) RequestHooks(handle, hooks);
        }

        /// <summary>FerroUI has shown or hidden the element itself, as a panel does with a container it keeps for later.</summary>
        internal void AdoptVisibility(bool value)
        {
            if (IsVisible == value) return;
            using (Adopting(IsVisibleProperty)) SetCurrentValue(IsVisibleProperty, value);
        }

        private protected override void OnBoundsRequested() => RequestHooks(FerroHandle, FerroHooks.Bounds);

        internal override void ElementRender(long drawingContext)
        {
            using var context = new FerroDrawingContext(drawingContext);
            Render(context);
        }

        internal static Rect RectOf(in FerroRect rect) => Unsafe.BitCast<FerroRect, Rect>(rect);
        internal override void ElementBoundsChanged(in FerroRect before, in FerroRect after) => RaisePropertyChanged(BoundsProperty, RectOf(before), RectOf(after));

        /// <summary>The layout places an element: what an override of ArrangeCore sets is not kept.</summary>
        public Rect Bounds { get => RectOf(FerroLayout.Bounds(Address)); protected set { } }

        /// <summary>Draws the elements of a class again when a value of these properties changes, or a brush, a pen or a geometry that is
        /// the value of one.</summary>
        protected static void AffectsRender<T>(params AvaloniaProperty[] properties) where T : Visual
        {
            static ulong HandleOf(object? value) => (value as AvaloniaObject)?.FerroHandle ?? 0;
            var observer = new Avalonia.Reactive.AnonymousObserver<AvaloniaPropertyChangedEventArgs>(static e =>
            {
                if (e.Sender is not T visual) return;
                if (!e.Property.PropertyType.IsValueType && (HandleOf(e.OldValue), HandleOf(e.NewValue)) is var (before, now) && (before | now) != 0)
                    FerroNative.Check(FerroImports.DrawsWith(visual.FerroHandle, before, now));
                visual.InvalidateVisual();
            });
            foreach (var property in properties) property.Changed.Subscribe(observer);
        }

        public void InvalidateVisual() => FerroNative.Invalidate(FerroHandle, 0);

        internal override bool OverridesMemberFor(AvaloniaProperty property)
            => base.OverridesMemberFor(property) || property == FlowDirectionProperty && IsOfApplication((Action)InvalidateMirrorTransform);

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == FlowDirectionProperty) InvalidateMirrorTransform();
        }
    }
}

namespace Avalonia.Controls
{
    public partial class NameScope
    {
        /// <summary>The names a scope has of its own.</summary>
        internal static IReadOnlyDictionary<string, object> NamesOf(INameScope? scope) => scope switch
        {
            NameScope own => own._inner,
            ChildNameScope child => NamesOf(child.Own),
            _ => System.Collections.Immutable.ImmutableDictionary<string, object>.Empty,
        };
    }

    internal partial class ChildNameScope
    {
        internal NameScope Own => _inner;
    }
}
