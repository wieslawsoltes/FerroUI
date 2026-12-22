#nullable enable
using System.Collections.Concurrent;
using System.Reflection;
using FerroAbi = FerroUI.Abi.Avalonia_Base.FerroAbi;

namespace Avalonia
{
    public partial class StyledElement
    {
        /// <summary>What few elements have, none without any of it.</summary>
        private protected ElementExtra? _extra;
        private protected ElementExtra Extra => _extra ??= new();
        private IResourceDictionary? _resources { get => _extra?.Resources; set => Extra.Resources = value; }
        private Styles? _styles { get => _extra?.Styles; set => Extra.Styles = value; }
        private bool _classesWatched;
        private FerroHooks _hooks;
        private bool _isElementKnown;

        /// <summary>What there is to know of a class: what FerroUI calls it for, whether it hears its logical children itself, and whether it is one of this
        /// package.</summary>
        private sealed record ClassFacts(FerroHooks Hooks, bool HearsChildren, bool IsOwn);
        private static readonly ConcurrentDictionary<Type, ClassFacts> s_classes = new();
        /// <summary>The same by the numbers of the classes (<see cref="FerroRecord.Class"/>).</summary>
        private static ClassFacts?[] s_numbered = new ClassFacts?[256];

        private ClassFacts FactsOf()
        {
            int number = FerroChanges.ClassOf(NativeRecord);
            var numbered = s_numbered;
            if ((uint)number < (uint)numbered.Length && numbered[number] is { } known) return known;
            var facts = s_classes.GetOrAdd(GetType(), static (type, first) => first.FactsOf(type), this);
            // Another thread may lose an entry here, and looks into the dictionary again.
            if (number >= numbered.Length) Array.Resize(ref numbered, number * 2);
            if (number != 0) (numbered[number], s_numbered) = (facts, numbered);
            return facts;
        }

        /// <summary>Asks this object, the first one of its class, and tells FerroUI of it.</summary>
        private ClassFacts FactsOf(Type type)
        {
            var facts = new ClassFacts(OverriddenMembers(), IsOfApplication((System.Collections.Specialized.NotifyCollectionChangedEventHandler)LogicalChildrenCollectionChanged), OwnAssemblies.Contains(type));
            ReportProperties(type);
            if (!facts.IsOwn) FerroClasses.SetStyleKey(type, StyleKey);
            FerroClasses.SetHooks(type, facts.Hooks & ~EachItself);
            return facts;
        }

        /// <summary>What FerroUI has to be asked for with each object of a class: it hears the objects themselves.</summary>
        private const FerroHooks EachItself = FerroHooks.Scroll;

        /// <summary>The element is the root of what is below it, wherever it is: FerroUI knows that of its own.</summary>
        private protected virtual bool IsRootItself => this is ILogicalRoot;

        /// <summary>What somebody hears of all elements.</summary>
        private FerroHooks HeardOfAll
            => !AvaloniaProperty.IsPlaceHeard ? 0 : (ParentProperty is { HasChangedObservers: true } || TemplatedParentProperty is { HasChangedObservers: true } || Visual.VisualParentProperty is { HasChangedObservers: true } && this is Visual
                ? FerroHooks.Places : 0) | (Visual.BoundsProperty is { HasChangedObservers: true } && this is Visual ? FerroHooks.Bounds : 0);

        protected override void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            var (hooks, hearsChildren, isOwn) = FactsOf();
            if (!isOwn) AvaloniaProperty.SendDefaults(this, GetType());
            if (IsMadeKnown) (_hooks, _isElementKnown) = (hooks & ~EachItself, true);
            // One of FerroUI goes on as it was: .NET only hears of it.
            if (_isOfFerro) hooks &= FerroHooks.Signals | FerroHooks.Trees | FerroHooks.Places;
            RequestHooks(handle, hooks | HeardOfAll);
            if (hearsChildren) _ = LogicalChildren;
        }

        /// <summary>Names the properties of a class whose values FerroUI has or changes itself (<c>bridge.json</c>), once for each class.</summary>
        private void ReportProperties(Type type)
        {
            for (var owner = type; owner != null && owner != typeof(Visual); owner = owner.BaseType)
            {
                if (!OwnAssemblies.Contains(owner)) continue;
                // The properties of a class are registered when one is used first, which may be after this.
                RuntimeHelpers.RunClassConstructor(owner.TypeHandle);
                foreach (var name in ReportedProperties.Of(owner.Name)) AvaloniaPropertyRegistry.Instance.FindRegistered(type, name)?.Report(this, owner);
            }
            foreach (var property in AvaloniaPropertyRegistry.Instance.GetRegisteredDirect(type)) _ = property.IsThere;
        }

        /// <summary>Has FerroUI call this object for <paramref name="hooks"/>, and find it for its element.</summary>
        private protected void RequestHooks(ulong handle, FerroHooks hooks)
        {
            if (handle == 0 || (hooks & ~_hooks) == 0 && _isElementKnown) return;
            _hooks |= hooks;
            FerroElementBridge.Attach(handle, Weak, _hooks);
            _isElementKnown = true;
        }

        /// <summary>The member of the FerroUI class.</summary>
        private protected void CallElementMember(int member) => FerroElementBridge.CallMember(FerroHandle, member);

        /// <summary>The classes; the pseudo classes among them are those of FerroUI, told from the first time somebody asks.</summary>
        public Classes Classes
        {
            get
            {
                if (!_classesWatched && (_classesWatched = FerroHandle != 0)) FerroElementBridge.WatchClasses(FerroHandle);
                return ClassList;
            }
        }

        internal Classes ClassList => _classes ??= new Classes { Owner = this };
        protected IPseudoClasses PseudoClasses => Classes;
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

        /// <summary>The styles of the element: those FerroUI has for it.</summary>
        public Styles Styles => _styles ??= MakeStyles();
        private unsafe Styles MakeStyles()
        {
            ulong handle;
            FerroAbi.Check(FerroAbi.ferro_styled_element_styles(FerroHandle, &handle));
            return FerroObjects.Take<Styles>(handle, () => new Styles(this))!;
        }
        IStyleHost? IStyleHost.StylingParent => GetStylingParentCore();
        internal virtual IStyleHost? GetStylingParentCore() => InheritanceParent as IStyleHost ?? Parent ?? (this as Visual)?.VisualParent as IStyleHost;
        public ThemeVariant ActualThemeVariant => NativeResources.VariantOf(this);

        protected virtual void OnDataContextChanged(EventArgs e) => _extra?.DataContextChanged?.Invoke(this, e);
        private protected override void OnChangedForHearers(AvaloniaProperty property)
        {
            if (ReferenceEquals(property, DataContextProperty)) _extra?.DataContextChanged?.Invoke(this, EventArgs.Empty);
        }
        internal override void ElementDataContext(bool isBegin) { if (isBegin) OnDataContextBeginUpdate(); else OnDataContextEndUpdate(); }
        internal override bool OverridesMemberFor(AvaloniaProperty property) => property == DataContextProperty && IsOfApplication((Action<EventArgs>)OnDataContextChanged);

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == DataContextProperty) OnDataContextChanged(EventArgs.Empty);
        }

        internal unsafe void AttachStyleForTest(Style style) => FerroCalls.StyleAttach((void*)style.NativeAddress, (void*)NativeAddress);

        // FerroUI hears of them from the list.
        void IStyleHost.StylesAdded(IReadOnlyList<IStyle> styles) { }
        void IStyleHost.StylesRemoved(IReadOnlyList<IStyle> styles) { }

        void ILogical.NotifyResourcesChanged(ResourcesChangedEventArgs e) => NativeResources.Notify(this);
    }

    public partial class Visual
    {
        /// <summary>FerroUI has shown or hidden the element itself, as a panel does with a container it keeps for later.</summary>
        internal void AdoptVisibility(bool value)
        {
            if (IsVisible == value) return;
            Adopt(IsVisibleProperty, value);
        }

        private protected override void OnBoundsRequested() => RequestHooks(FerroHandle, FerroHooks.Bounds);

        internal override void ElementRender(long drawingContext)
        {
            using var context = new FerroDrawingContext(drawingContext);
            Render(context);
        }

        internal static ref readonly Rect RectOf(in FerroRect rect) => ref Unsafe.As<FerroRect, Rect>(ref Unsafe.AsRef(in rect));
        internal override void ElementBoundsChanged(in FerroRect before, in FerroRect after) => RaisePropertyChanged(BoundsProperty, RectOf(before), RectOf(after));

        /// <summary>The layout places an element: what an override of ArrangeCore sets is not kept.</summary>
        public Rect Bounds { get => RectOf(in FerroLayout.Bounds(Address)); protected set { } }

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
        internal static Dictionary<string, object> NamesOf(INameScope? scope) => (scope as NameScope ?? (scope as ChildNameScope)?.Own)?._inner ?? [];
    }

    internal partial class ChildNameScope
    {
        internal NameScope Own => _inner;
    }
}
