#nullable enable
using System;
using System.Collections;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Threading;
using System.Threading.Tasks;
using Avalonia.Collections;
using Avalonia.Controls;
using Avalonia.Data;
using Avalonia.Interactivity;
using Avalonia.Layout;
using Avalonia.LogicalTree;
using Avalonia.Media;
using Avalonia.Styling;
using Avalonia.Utilities;
using Avalonia.Threading;
using FerroUI.Avalonia.Interop;
using FerroAbi = FerroUI.Abi.Avalonia_Base.FerroAbi;

namespace Avalonia
{
    public partial class StyledElement : global::Avalonia.Controls.IResourceListener
    {
        /// <summary>The children: one of them itself, the list of a panel (both only of children this is the parent of), or a list of
        /// their own, made when somebody asks for it.</summary>
        private protected object? _logical;
        private protected HeldAs _logicalAs;
        /// <summary>This class keeps the lists of children of .NET after FerroUI changed its own (the child of a decorator, the children of a panel, a
        /// template), or before it does: a change of them is not made in FerroUI a second time.</summary>
        private protected bool IsAdopting;
        /// <summary>What few elements have, none without any of it.</summary>
        private protected ElementExtra? _extra;
        private protected ElementExtra Extra => _extra ??= new();
        private IResourceDictionary? _resources { get => _extra?.Resources; set => Extra.Resources = value; }
        private Styles? _styles { get => _extra?.Styles; set => Extra.Styles = value; }
        private StyledElement? _parent;
        private bool _isInitialized;

        /// <summary>The element is a root: a test of its type takes longer than what is asked for it.</summary>
        private protected bool _isLogicalRoot;

        public StyledElement()
        {
            // What is known of the class says it for others.
            if (NativeRecord == 0 && this is ILogicalRoot) IsRootItself();
        }

        private protected void IsRootItself() => (_isLogicalRoot, _logicalRoot) = (true, (ILogicalRoot)this);

        private bool _classesWatched;
        private protected bool IsAttachmentWatched;

        /// <summary>The classes; the pseudo classes among them are those of FerroUI, told from the first time somebody asks.</summary>
        public Classes Classes
        {
            get
            {
                if (!_classesWatched) WatchClasses();
                return ClassList;
            }
        }

        internal Classes ClassList => _classes ??= new Classes { Owner = this };
        protected IPseudoClasses PseudoClasses => ClassList;

        private void WatchClasses()
        {
            _classesWatched = true;
            if (this is Visual visual && visual.FerroHandle is not 0 and var handle && FerroNative.IsAvailable)
                FerroElementBridge.WatchClasses(visual.EnsureElement(handle));
        }

        public string? Name
        {
            get => _name;
            set
            {
                if (string.Equals(_name, value, StringComparison.Ordinal)) return;
                if (((ILogical)this).IsAttachedToLogicalTree && InitCount == 0)
                    throw new InvalidOperationException("Cannot set Name after control has been added to logical tree.");
                var old = _name;
                _name = value;
                unsafe { fixed (byte* text = FerroBound.Utf8(value, stackalloc byte[128], out long length)) FerroAbi.Check(FerroAbi.ferro_styled_element_set_name(FerroHandle, value is null ? (byte)0 : (byte)1, text, length)); }
                SetDirectStoreValue(NameProperty, value);
                RaisePropertyChanged(NameProperty, old!, value!);
            }
        }

        public StyledElement? Parent => _parent;
        ILogical? ILogical.LogicalParent => _parent;
        IAvaloniaReadOnlyList<ILogical> ILogical.LogicalChildren => LogicalChildren;
        protected internal IAvaloniaList<ILogical> LogicalChildren => _logicalAs == HeldAs.List ? Unsafe.As<AvaloniaList<ILogical>>(_logical!) : CreateLogicalChildren();

        /// <summary>An application does not hear of the logical children through an override, so they need no list for it.</summary>
        private protected virtual bool KeepsChildrenPlain => false;

        /// <summary>What is held of the children: none, one, a list of their own, or the list of a panel. A type test takes longer than all else a walk of the
        /// tree does.</summary>
        private protected enum HeldAs : byte { None, One, List, Panel }

        /// <summary>The logical children, without a list made of them.</summary>
        internal int LogicalCount => _logicalAs switch
        {
            HeldAs.None => 0,
            HeldAs.One => 1,
            HeldAs.List => Unsafe.As<AvaloniaList<ILogical>>(_logical!).Count,
            _ => Unsafe.As<System.Collections.IList>(_logical!).Count,
        };
        internal ILogical? LogicalAt(int index) => _logicalAs == HeldAs.List ? Unsafe.As<AvaloniaList<ILogical>>(_logical!)[index] : ElementAt(index);

        /// <summary>A logical child that is an element; one of the list of a panel may come in just now, and is none yet.</summary>
        private StyledElement? ElementAt(int index)
        {
            if (_logicalAs == HeldAs.List) return Unsafe.As<AvaloniaList<ILogical>>(_logical!)[index] as StyledElement;
            var child = Unsafe.As<StyledElement>(_logicalAs == HeldAs.One ? _logical : Unsafe.As<System.Collections.IList>(_logical!)[index]);
            return ReferenceEquals(child?._parent, this) ? child : null;
        }

        public AvaloniaObject? TemplatedParent
        {
            get => _templatedParent;
            internal set
            {
                if (ReferenceEquals(_templatedParent, value)) return;
                var old = _templatedParent;
                _templatedParent = value;
                RaisePropertyChanged(TemplatedParentProperty, old!, value!);
            }
        }

        public bool IsInitialized => _isInitialized;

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
            return Existing(handle, () => new Styles(this))!;
        }
        IStyleHost? IStyleHost.StylingParent => GetStylingParentCore();

        internal virtual IStyleHost? GetStylingParentCore()
        {
            return InheritanceParent as IStyleHost ?? _parent ?? (this as Visual)?.VisualParent as IStyleHost;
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
        public event EventHandler? Initialized
        {
            add => Extra.Initialized += value;
            remove { if (_extra != null) _extra.Initialized -= value; }
        }
        public event EventHandler<LogicalTreeAttachmentEventArgs>? AttachedToLogicalTree
        {
            add => Extra.AttachedToLogicalTree += value;
            remove { if (_extra != null) _extra.AttachedToLogicalTree -= value; }
        }
        public event EventHandler<LogicalTreeAttachmentEventArgs>? DetachedFromLogicalTree
        {
            add => Extra.DetachedFromLogicalTree += value;
            remove { if (_extra != null) _extra.DetachedFromLogicalTree -= value; }
        }
        public event EventHandler<ResourcesChangedEventArgs>? ResourcesChanged
        {
            add { NativeResources.Watch(this, NativeResources.Changed, ref Extra.Watched); Extra.ResourcesChanged += value; }
            remove { if (_extra != null) _extra.ResourcesChanged -= value; }
        }

        private AvaloniaList<ILogical> CreateLogicalChildren()
        {
            int count = LogicalCount;
            var list = new AvaloniaList<ILogical>(Math.Max(count, 2)) { ResetBehavior = ResetBehavior.Remove };
            for (int i = 0; i < count; i++) if (LogicalAt(i) is { } child) list.Add(child);
            list.CollectionChanged += LogicalChildrenCollectionChanged;
            (_logical, _logicalAs) = (list, HeldAs.List);
            return list;
        }

        protected virtual void LogicalChildrenCollectionChanged(object? sender, System.Collections.Specialized.NotifyCollectionChangedEventArgs e)
        {
            using var handling = new AdoptionScope(this, false, out bool isKnown);
            for (int i = 0; i < e.OldItems?.Count; i++) LogicalChildGone(e.OldItems[i], isKnown);
            for (int i = 0; i < e.NewItems?.Count; i++)
            {
                var item = e.NewItems[i];
                if (item is StyledElement newSe)
                {
                    if (newSe._parent == null)
                        newSe.SetLogicalParent(this, isKnown);
                    else if (!newSe.IsInLogicalTree && GetLogicalRoot() is { } myRoot)
                        newSe.AttachToLogicalTree(new LogicalTreeAttachmentEventArgs(myRoot, newSe, this));
                }
                else if (item is ISetLogicalParent slp && ((ILogical)item).LogicalParent == null) slp.SetParent(this);
            }
        }

        private void LogicalChildGone(object? item, bool isKnown)
        {
            if (item is StyledElement oldSe)
            {
                if (ReferenceEquals(oldSe._parent, this))
                    oldSe.SetLogicalParent(null, isKnown);
                else if (oldSe._logicalRoot != null && !oldSe._isLogicalRoot)
                    oldSe.DetachFromLogicalTree(new LogicalTreeAttachmentEventArgs(oldSe._logicalRoot, oldSe, this));
            }
            else if (item is ISetLogicalParent slp && ReferenceEquals(((ILogical)item).LogicalParent, this)) slp.SetParent(null);
        }

        internal ILogicalRoot? GetLogicalRoot()
        {
            if (_logicalRoot != null) return _logicalRoot;
            return _parent?.GetLogicalRoot();
        }

        // A root is its own from its constructor on.
        bool ILogical.IsAttachedToLogicalTree => IsInLogicalTree;
        private bool IsInLogicalTree => _logicalRoot != null;

        /// <summary>As <c>OnOwnPropertyChanged</c>, for <see cref="OnAttachedToLogicalTree"/>.</summary>
        private protected virtual void OnOwnAttachedToLogicalTree() { }

        void ILogical.NotifyAttachedToLogicalTree(LogicalTreeAttachmentEventArgs e) => AttachToLogicalTree(e);
        void ILogical.NotifyDetachedFromLogicalTree(LogicalTreeAttachmentEventArgs e) => DetachFromLogicalTree(e);

        private void AttachToLogicalTree(LogicalTreeAttachmentEventArgs e)
        {
            if (!_isLogicalRoot && _parent == null)
                throw new InvalidOperationException($"Cannot attach element '{GetType().Name}' with null LogicalParent to logical tree.");
            if (_logicalRoot != null && !_isLogicalRoot) return;
            _logicalRoot = e.Root;

            // FerroUI gave the element its styles when it came into the tree.
            if (InitCount == 0) InitializeIfNeeded();

            OnOwnAttachedToLogicalTree();
            OnAttachedToLogicalTree(e);
            _extra?.AttachedToLogicalTree?.Invoke(this, e);
            OnOwnAttachCompleted();

            for (int i = 0; i < LogicalCount; i++)
                if (ElementAt(i) is { IsInLogicalTree: false } child) child.AttachToLogicalTree(e);
        }

        /// <summary>The element is in the tree, and its bindings to what is around it have their values.</summary>
        private protected virtual void OnOwnAttachCompleted() { }

        private void DetachFromLogicalTree(LogicalTreeAttachmentEventArgs e)
        {
            if (_logicalRoot == null) return;
            if (!_isLogicalRoot)
                _logicalRoot = null;

            OnDetachedFromLogicalTree(e);
            _extra?.DetachedFromLogicalTree?.Invoke(this, e);

            for (int i = 0; i < LogicalCount; i++)
                if (ElementAt(i) is { IsInLogicalTree: true } child) child.DetachFromLogicalTree(e);
        }

        /// <summary>FerroUI knows, or will, what changes in the lists of an element meanwhile (<see cref="IsAdopting"/>). What handlers change while such a change is
        /// told is one of theirs, and FerroUI hears of it.</summary>
        internal readonly ref struct AdoptionScope
        {
            private readonly StyledElement _owner;
            private readonly bool _before;
            public AdoptionScope(StyledElement owner, bool isAdopting, out bool before)
            {
                (_owner, _before) = (owner, before = owner.IsAdopting);
                owner.IsAdopting = isAdopting;
            }
            public AdoptionScope(StyledElement owner) : this(owner, true, out _) { }
            public void Dispose() => _owner.IsAdopting = _before;
        }

        /// <summary>Takes a child FerroUI has, which may be in <paramref name="all"/>, a list of all children: no other is made then. FerroUI has the child of a panel
        /// inherit from this element, and one it <paramref name="inherits"/> for.</summary>
        internal void AdoptLogicalChild(StyledElement child, System.Collections.IList? all = null, bool inherits = false)
        {
            if (child._parent is null && (_logical is null || all != null && ReferenceEquals(_logical, all)) && KeepsChildrenPlain)
            {
                (_logical, _logicalAs) = (all ?? (object)child, all != null ? HeldAs.Panel : HeldAs.One);
                child.SetLogicalParent(this, isKnown: true, inherits || all != null);
                return;
            }
            var children = LogicalChildren;
            using var adoption = new AdoptionScope(this);
            children.Add(child);
        }

        internal void ReleaseLogicalChild(StyledElement child, int at = -1)
        {
            if (_logicalAs == HeldAs.List)
            {
                using var adoption = new AdoptionScope(this);
                RemoveFrom(Unsafe.As<AvaloniaList<ILogical>>(_logical!), child, at);
            }
            else if (_logicalAs != HeldAs.None && ReferenceEquals(child._parent, this))
            {
                if (ReferenceEquals(_logical, child)) (_logical, _logicalAs) = (null, HeldAs.None);
                child.SetLogicalParent(null, isKnown: true);
            }
        }

        /// <summary>Takes a child out of a list, where it is likely at <paramref name="at"/>: a search for each child of a panel
        /// takes the square of their number.</summary>
        private protected static void RemoveFrom<T>(AvaloniaList<T> list, T child, int at) where T : class
        {
            if ((uint)at < (uint)list.Count && ReferenceEquals(list[at], child)) list.RemoveAt(at);
            else list.Remove(child);
        }

        /// <summary>Gives the element a logical parent, or none; <paramref name="isKnown"/> says that FerroUI does too, by itself or by a call that follows,
        /// and <paramref name="inherits"/> that the element inherits from it there then.</summary>
        internal void SetLogicalParent(StyledElement? parent, bool isKnown = false, bool inherits = false)
        {
            if (ReferenceEquals(_parent, parent)) return;
            if (!isKnown && FerroNative.IsAvailable)
            {
                var h = FerroHandle;
                var ph = parent?.FerroHandle ?? 0;
                if (h != 0 && (ph != 0 || parent == null)) FerroElementBridge.SetLogicalParent(h, ph);
            }
            var oldParent = _parent;

            if (parent == null)
            {
                var prevRoot = _logicalRoot;
                _parent = null;
                Inherits(null, prevRoot);

                if (prevRoot != null && !_isLogicalRoot) DetachFromLogicalTree(new(prevRoot, this, oldParent));

                if (IsHeard(ParentProperty)) RaisePropertyChanged(ParentProperty, oldParent!, null!);
                return;
            }

            _parent = parent;
            var root = parent.GetLogicalRoot();
            // What a presenter shows inherits from the presenter, whose control is the parent.
            if (InheritanceParent is null) Inherits(parent, root);

            if (root != null && !_isLogicalRoot) AttachToLogicalTree(new(root, this, parent));

            if (IsHeard(ParentProperty)) RaisePropertyChanged(ParentProperty, oldParent!, parent);
            // FerroUI tells those that come into a tree; a root that is put into one is in its own already.
            if (_isLogicalRoot) NativeResources.Notify(this);

            // In a tree that is shown handlers read the values before FerroUI knows the parent.
            void Inherits(StyledElement? from, ILogicalRoot? root)
            {
                if (inherits && root is null) TakeInheritanceParent(from);
                else InheritanceParent = from;
            }
        }
        protected virtual void OnDataContextChanged(EventArgs e) => _extra?.DataContextChanged?.Invoke(this, e);
        internal override void ElementDataContext(bool isBegin) { if (isBegin) OnDataContextBeginUpdate(); else OnDataContextEndUpdate(); }
        internal override bool OverridesMemberFor(AvaloniaProperty property) => property == DataContextProperty && IsOfApplication((Action<EventArgs>)OnDataContextChanged);

        /// <summary>Takes the values that are inherited from an element that is no logical parent.</summary>
        internal void InheritFrom(StyledElement? parent)
        {
            InheritanceParent = parent;
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == DataContextProperty) OnDataContextChanged(EventArgs.Empty);
            else if (change.Property.IsClass)
            {
                var name = change.Property.Name["Classes.".Length..];
                if (change.NewValue is true) ClassList.Add(name);
                else ClassList.Remove(name);
            }
        }

        /// <summary>FerroUI gives an element its theme and its styles when it comes into the tree, and again before a layout.</summary>
        public bool ApplyStyling()
        {
            if (InitCount > 0) return false;
            FerroElementBridge.Call(Style);
            return true;

            unsafe int Style() { byte applied; return FerroAbi.ferro_styled_element_apply_styling(FerroHandle, &applied); }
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
            for (StyledElement? cur = this; cur != null; cur = cur._parent)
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

        /// <summary>The count is FerroUI's: an element that comes into the tree meanwhile gets its styles at the end.</summary>
        public virtual void BeginInit() => InitCount++;

        public virtual void EndInit()
        {
            if (InitCount == 0)
                throw new InvalidOperationException("EndInit called without matching BeginInit.");
            InitCount--;
            if (InitCount == 0)
            {
                if (IsInLogicalTree) ApplyStyling();
                InitializeIfNeeded();
            }
        }

        protected void InitializeIfNeeded()
        {
            if (InitCount == 0 && !_isInitialized)
            {
                _isInitialized = true;
                InitializeInFerro();
                OnInitialized();
            }
        }

        protected virtual void OnInitialized() => _extra?.Initialized?.Invoke(this, EventArgs.Empty);

        void ISetLogicalParent.SetParent(ILogical? parent) => SetLogicalParent(parent as StyledElement);
    }

    [global::FerroUI.Avalonia.Interop.FerroHears("FlowDirection")]
    public partial class Visual
    {
        /// <summary>As the logical children are held.</summary>
        private object? _visual;
        private HeldAs _visualAs;
        private bool _keepsChildrenPlain;
        private protected override bool KeepsChildrenPlain => _keepsChildrenPlain;
        private Visual? _visualRoot;
        private bool _isElementKnown;
        private FerroHooks _hooks;
        private bool _isInPopup;

        /// <summary>What there is to know of a class: the members of the layout and of the drawing an application overrides, whether FerroUI changes properties of
        /// it, and whether it is one of this package.</summary>
        private sealed record ClassFacts(FerroHooks Hooks, bool Reports, bool KeepsPlain, bool IsOwn, bool IsRoot);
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
                s_classes[type] = facts = new(OverriddenMembers(), ReportProperties(type), !IsOfApplication((System.Collections.Specialized.NotifyCollectionChangedEventHandler)LogicalChildrenCollectionChanged), isOwn, this is ILogicalRoot);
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
            => (IsOfApplication((Action<DrawingContext>)Render) ? FerroHooks.Render : 0)
            | (IsOfApplication((Action)OnDataContextBeginUpdate) || IsOfApplication((Action)OnDataContextEndUpdate) ? FerroHooks.DataContext : 0) | (HearsInApplication ? FerroHooks.Bounds : 0);

        protected override void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            var facts = FactsOf();
            (var hooks, var reports, _keepsChildrenPlain, bool isOwn, bool isRoot) = facts;
            if (isRoot) IsRootItself();
            if (!isOwn) AvaloniaProperty.SendDefaults(this, GetType());
            if (IsMadeKnown) (_hooks, _isElementKnown) = (hooks, true);
            // One of FerroUI goes on as it was: .NET only hears of it.
            if (FerroObjects.IsTaking) hooks &= FerroHooks.Signals;
            if (BoundsProperty is { HasChangedObservers: true }) hooks |= FerroHooks.Bounds;
            if (hooks != FerroHooks.None || reports) RequestHooks(handle, hooks);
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

        /// <summary>The element is the value of a property: FerroUI shows it where it belongs, and says when.</summary>
        internal void WatchAttachment()
        {
            if (IsAttachmentWatched || _visualParent != null || FerroHandle is not (not 0 and var handle)) return;
            IsAttachmentWatched = true;
            FerroElementBridge.WatchAttachment(EnsureElement(handle));
        }

        /// <summary>Makes the object of a root .NET has none for, as a popup of its own window.</summary>
        internal static Func<ulong, Visual?>? RootOf { get; set; }

        /// <summary>Makes the object of what shows the content of a popup over a window, from its handle.</summary>
        internal static Func<ulong, Visual?>? HostOf { get; set; }

        /// <summary>What shows this element, the content of a popup, and is above it in the tree.</summary>
        private Visual? _popupHost { get => _extra?.PopupHost; set => Extra.PopupHost = value; }

        /// <summary>Puts an element FerroUI made and shows itself under this one, for who walks the tree.</summary>
        internal void ShowOwn(Visual child)
        {
            if (child._visualParent is null && !ReferenceEquals(child, this)) AdoptVisualChild(child);
        }

        private void LeaveHost(Visual host)
        {
            if (_extra != null) _extra.PopupHost = null;
            using (new AdoptionScope(host)) host.KnownVisuals.Remove(this);
            if (host._visualParent is not { } above || !host.KnownVisuals.All(static left => left._isFound)) return;
            using (new AdoptionScope(above)) above.KnownVisuals.Remove(host);
        }

        internal override void ElementAttached(ulong root, bool isAttached)
        {
            if (_visualParent != null && (_visualParent != _popupHost || isAttached)) return;
            if (isAttached && Parent == null && FerroElementBridge.ElementOf(FerroImports.PopupOwner(FerroHandle)) is StyledElement belongsTo)
            {
                // A menu or a tip, which is in no tree while it is closed.
                _isInPopup = true;
                SetLogicalParent(belongsTo, isKnown: true);
            }
            else if (!isAttached && _isInPopup)
            {
                _isInPopup = false;
                SetLogicalParent(null, isKnown: true);
            }
            if (!isAttached)
            {
                if (_popupHost is { } left) LeaveHost(left);
                else DetachAsVisualRoot();
                return;
            }
            var owner = FerroElementBridge.ElementOf(root) as Visual;
            if ((owner is null ? RootOf?.Invoke(root) : HostOf?.Invoke(FerroImports.PopupHost(FerroHandle))) is { } host)
            {
                if (owner is null) host.AttachAsVisualRoot();
                else owner.ShowOwn(host);
                _popupHost = host;
                host.ShowOwn(this);
            }
            else
            {
                // For a root only FerroUI knows, the tree here is as high as it goes.
                var top = owner ?? _visualParent?._visualRoot ?? this;
                AttachSubtreeToVisualRoot(top, new VisualTreeAttachmentEventArgs(this, top));
            }
        }

        /// <summary>Takes the classes FerroUI gave an element it made.</summary>
        internal unsafe void AdoptClasses()
        {
            var handle = FerroHandle;
            foreach (var name in System.Text.Encoding.UTF8.GetString(Media.Imaging.NativeBytes.Of((write, state) => FerroImports.Classes(handle, write, state)).ToArray()).Split('\n', StringSplitOptions.RemoveEmptyEntries))
                if (name[0] != ':') ClassList.Adopt(name, true);
        }

        /// <summary>FerroUI changed the children of a panel it fills itself (0), or the values a template reads of the control (1).</summary>
        internal override void ElementMade(int what)
        {
            if (what == 5) ReadVisuals();
        }
        internal override void ElementClassChanged(ReadOnlySpan<byte> name, bool has) => ClassList.Adopt(string.Intern(System.Text.Encoding.UTF8.GetString(name)), has);

        /// <summary>The element at the end of a path of handles below this one gets an object FerroUI finds.</summary>
        internal override void ElementFindElement(ReadOnlySpan<ulong> path)
        {
            StyledElement current = this;
            foreach (var handle in path)
                if (ChildOf(current, handle) is { } child) current = child;
            if (!ReferenceEquals(current, this)) (current as Visual)?.EnsureElement();
        }

        private static StyledElement? ChildOf(StyledElement parent, ulong handle)
        {
            for (int i = 0; i < (parent as Visual)?.VisualCount; i++)
                if (((Visual)parent).VisualAt(i) is { } child && child.FerroHandle == handle) return child;
            for (int i = 0; i < parent.LogicalCount; i++)
                if (parent.LogicalAt(i) is StyledElement element && element.FerroHandle == handle) return element;
            return null;
        }

        /// <summary>The member of the FerroUI class.</summary>
        private protected void CallElementMember(int member) => FerroElementBridge.CallMember(EnsureElement(), member);

        /// <summary>Has FerroUI call this object for <paramref name="hooks"/>.</summary>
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
        private protected override void OnReportRequested() => EnsureElement();

        /// <summary>FerroUI finds this object, and tells it what it listens to.</summary>
        private protected bool IsElementKnown => _isElementKnown;

        /// <summary>Makes this object the one FerroUI finds for its element.</summary>
        internal ulong EnsureElement(ulong handle)
        {
            RequestHooks(handle, FerroHooks.None);
            return handle;
        }

        internal ulong EnsureElement() => EnsureElement(FerroHandle);

        /// <summary>FerroUI has shown or hidden the element itself, as a panel does with a container it keeps for later.</summary>
        internal void AdoptVisibility(bool value)
        {
            if (IsVisible == value) return;
            IsSyncSuspended = true;
            try { SetCurrentValue(IsVisibleProperty, value); }
            finally { IsSyncSuspended = false; }
        }

        private protected override void OnBoundsRequested() => RequestHooks(FerroHandle, FerroHooks.Bounds);

        internal override void ElementRender(long drawingContext)
        {
            using var context = new FerroDrawingContext(drawingContext);
            Render(context);
        }

        internal override void ElementBoundsChanged(in FerroRect before, in FerroRect after)
            => RaisePropertyChanged(BoundsProperty, new Rect(before.X, before.Y, before.Width, before.Height), new Rect(after.X, after.Y, after.Width, after.Height));

        protected internal IAvaloniaList<Visual> VisualChildren
        {
            get
            {
                if (!_isAsked && !IsAdopting) AskForVisuals();
                return KnownVisuals;
            }
        }

        /// <summary>Those .NET knows already.</summary>
        internal IAvaloniaList<Visual> KnownVisuals => _visualAs == HeldAs.List ? Unsafe.As<AvaloniaList<Visual>>(_visual!) : CreateVisualChildren();
        internal bool HasVisualChildren => VisualCount > 0;

        /// <summary>Those .NET knows already, without a list made of them.</summary>
        internal int VisualCount => _visualAs switch
        {
            HeldAs.None => 0,
            HeldAs.One => 1,
            HeldAs.List => Unsafe.As<AvaloniaList<Visual>>(_visual!).Count,
            _ => Unsafe.As<System.Collections.IList>(_visual!).Count,
        };
        internal Visual? VisualAt(int index)
        {
            if (_visualAs == HeldAs.List) return Unsafe.As<AvaloniaList<Visual>>(_visual!)[index];
            var child = Unsafe.As<Visual>(_visualAs == HeldAs.One ? _visual : Unsafe.As<System.Collections.IList>(_visual!)[index]);
            return ReferenceEquals(child?._visualParent, this) ? child : null;
        }
        protected internal Visual? VisualRoot => _visualRoot;
        public bool IsEffectivelyVisible => IsVisible && (_visualParent == null || _visualParent.IsEffectivelyVisible);

        private AvaloniaList<Visual> CreateVisualChildren()
        {
            int count = VisualCount;
            var list = new AvaloniaList<Visual>(Math.Max(count, 2)) { ResetBehavior = ResetBehavior.Remove };
            for (int i = 0; i < count; i++) if (VisualAt(i) is { } child) list.Add(child);
            list.CollectionChanged += OnVisualChildrenChanged;
            (_visual, _visualAs) = (list, HeldAs.List);
            return list;
        }

        private void OnVisualChildrenChanged(object? sender, System.Collections.Specialized.NotifyCollectionChangedEventArgs e)
        {
            using var handling = new AdoptionScope(this, false, out bool isKnown);
            if (!isKnown) SyncVisualChildren(e);
            for (int i = 0; i < e.OldItems?.Count; i++) if (e.OldItems[i] is Visual child) VisualChildGone(child);
            for (int i = 0; i < e.NewItems?.Count; i++) if (e.NewItems[i] is Visual child) VisualChildCame(child);
        }

        private void VisualChildGone(Visual child)
        {
            if (!ReferenceEquals(child._visualParent, this)) return;
            if (child._visualRoot != null)
                child.DetachSubtreeFromVisualRoot(new VisualTreeAttachmentEventArgs(this, child._visualRoot));
            child._visualParent = null;
            child.OnVisualParentChanged(this, null!);
        }

        private void VisualChildCame(Visual child)
        {
            var oldParent = child._visualParent;
            if (!ReferenceEquals(oldParent, this))
            {
                if (child.Parent == null && child.InheritanceParent == null) child.InheritFrom(this);
                child._visualParent = this;
                child.OnVisualParentChanged(oldParent!, this);
            }
            if (_visualRoot != null && !ReferenceEquals(child._visualRoot, _visualRoot))
                child.AttachSubtreeToVisualRoot(_visualRoot, new VisualTreeAttachmentEventArgs(this, _visualRoot));
        }

        /// <summary>As <see cref="StyledElement.AdoptLogicalChild"/>.</summary>
        internal void AdoptVisualChild(Visual child, System.Collections.IList? all = null)
        {
            if (child._visualParent is null && (_visual is null || all != null && ReferenceEquals(_visual, all)))
            {
                (_visual, _visualAs) = (all ?? (object)child, all != null ? HeldAs.Panel : HeldAs.One);
                VisualChildCame(child);
                return;
            }
            var children = KnownVisuals;
            using var adoption = new AdoptionScope(this);
            children.Add(child);
        }

        internal void ReleaseVisualChild(Visual child, int at = -1)
        {
            if (_visualAs == HeldAs.None) return;
            if (_visualAs == HeldAs.List)
            {
                using var adoption = new AdoptionScope(this);
                RemoveFrom(Unsafe.As<AvaloniaList<Visual>>(_visual!), child, at);
                return;
            }
            if (ReferenceEquals(_visual, child)) (_visual, _visualAs) = (null, HeldAs.None);
            VisualChildGone(child);
        }

        public event EventHandler<VisualTreeAttachmentEventArgs>? AttachedToVisualTree
        {
            add => Extra.AttachedToVisualTree += value;
            remove { if (_extra != null) _extra.AttachedToVisualTree -= value; }
        }
        public event EventHandler<VisualTreeAttachmentEventArgs>? DetachedFromVisualTree
        {
            add => Extra.DetachedFromVisualTree += value;
            remove { if (_extra != null) _extra.DetachedFromVisualTree -= value; }
        }

        /// <summary>Makes a change an application made to the visual children in the element as well.</summary>
        private void SyncVisualChildren(System.Collections.Specialized.NotifyCollectionChangedEventArgs e)
        {
            var parent = FerroHandle;
            if (parent == 0 || !FerroNative.IsAvailable) return;
            if (e.OldItems != null)
            {
                foreach (var item in e.OldItems)
                    if (item is Visual { FerroHandle: not 0 } child) FerroElementBridge.RemoveVisualChild(parent, child.FerroHandle);
            }
            if (e.NewItems == null) return;
            int index = e.NewStartingIndex;
            for (int i = 0; i < e.NewItems.Count; i++)
            {
                var item = e.NewItems[i];
                if (item is Visual { FerroHandle: not 0 } child) FerroElementBridge.InsertVisualChild(parent, child.FerroHandle, index);
                if (index >= 0) index++;
            }
        }

        public Rect Bounds
        {
            get
            {
                var b = FerroLayout.Bounds(Address);
                return new Rect(b.X, b.Y, b.Width, b.Height);
            }
            // The layout places an element: what an override of ArrangeCore sets is not kept.
            protected set { }
        }

        /// <summary>Draws the elements of a class again when a value of these properties changes, or a brush, a pen or a geometry that is
        /// the value of one.</summary>
        protected static void AffectsRender<T>(params AvaloniaProperty[] properties) where T : Visual
        {
            var observer = new Avalonia.Reactive.AnonymousObserver<AvaloniaPropertyChangedEventArgs>(static e =>
            {
                if (e.Sender is not T visual) return;
                if (e.OldValue is AvaloniaObject or null && e.NewValue is AvaloniaObject or null) visual.DrawWith(e.OldValue as AvaloniaObject, e.NewValue as AvaloniaObject);
                visual.InvalidateVisual();
            });
            foreach (var property in properties) property.Changed.Subscribe(observer);
        }

        private List<DrawnValue>? _drawnWith { get => _extra?.DrawnWith; set => Extra.DrawnWith = value; }

        private void DrawWith(AvaloniaObject? before, AvaloniaObject? now)
        {
            if (before != null && _drawnWith?.FindIndex(one => ReferenceEquals(one.Value, before)) is >= 0 and var at)
            {
                _drawnWith[at].End();
                _drawnWith.RemoveAt(at);
            }
            if (now != null) (_drawnWith ??= new(1)).Add(new DrawnValue(this, now));
        }

        /// <summary>A value an element draws with: a change of it draws the element again, which it does not keep alive.</summary>
        internal sealed class DrawnValue
        {
            private readonly WeakReference<Visual> _visual;
            internal AvaloniaObject Value { get; }

            internal DrawnValue(Visual visual, AvaloniaObject value)
            {
                (_visual, Value) = (new(visual), value);
                value.PropertyChanged += OnChanged;
            }

            internal void End() => Value.PropertyChanged -= OnChanged;

            private void OnChanged(object? sender, AvaloniaPropertyChangedEventArgs e)
            {
                if (_visual.TryGetTarget(out var visual)) visual.InvalidateVisual();
                else End();
            }
        }

        public void InvalidateVisual()
        {
            var h = FerroHandle;
            FerroNative.Invalidate(h, 0);
        }
        protected virtual void OnAttachedToVisualTreeCore(VisualTreeAttachmentEventArgs e)
        {
            OnAttachedToVisualTree(e);
            _extra?.AttachedToVisualTree?.Invoke(this, e);
        }
        protected virtual void OnDetachedFromVisualTreeCore(VisualTreeAttachmentEventArgs e)
        {
            OnDetachedFromVisualTree(e);
            _extra?.DetachedFromVisualTree?.Invoke(this, e);
        }

        internal void AttachAsVisualRoot()
        {
            if (ReferenceEquals(_visualRoot, this)) return;
            var args = new VisualTreeAttachmentEventArgs(this, this);
            AttachSubtreeToVisualRoot(this, args);
        }

        internal void DetachAsVisualRoot()
        {
            if (_visualRoot == null) return;
            var args = new VisualTreeAttachmentEventArgs(this, _visualRoot);
            DetachSubtreeFromVisualRoot(args);
        }

        private void AttachSubtreeToVisualRoot(Visual root, VisualTreeAttachmentEventArgs args)
        {
            if (ReferenceEquals(_visualRoot, root)) return;
            _visualRoot = root;
            SetLeftTree(false);
            InitializeIfNeeded();
            OnAttachedToVisualTreeCore(args);
            for (int i = 0; i < VisualCount; i++) VisualAt(i)?.AttachSubtreeToVisualRoot(root, args);
        }

        private void DetachSubtreeFromVisualRoot(VisualTreeAttachmentEventArgs args)
        {
            if (_visualRoot == null) return;
            for (int i = 0; i < VisualCount; i++) VisualAt(i)?.DetachSubtreeFromVisualRoot(args);
            _visualRoot = null;
            SetLeftTree(true);
            OnDetachedFromVisualTreeCore(args);
        }

        /// <summary>Keeps the .NET trees after FerroUI took the child (<see cref="StyledElement.AdoptionScope"/>).</summary>
        internal void AttachVisualChild(Visual child, System.Collections.IList? all = null)
        {
            if (!ReferenceEquals(child._visualParent, this))
                AdoptVisualChild(child, all);
            if (!ReferenceEquals(child.Parent, this) && child.Parent == null)
                child.SetLogicalParent(this, isKnown: true);
        }

        /// <summary>Takes a range of children out of both lists at once, where they are one range of each.</summary>
        private protected bool ReleaseRange(System.Collections.IList children, int at)
        {
            if (!IsRange<Visual>(_visual) || !IsRange<ILogical>(_logical)) return false;
            using var adoption = new AdoptionScope(this);
            if (_logical is AvaloniaList<ILogical> logical) logical.RemoveRange(at, children.Count);
            else foreach (StyledElement child in children) ReleaseLogicalChild(child);
            if (_visual is AvaloniaList<Visual> visual) visual.RemoveRange(at, children.Count);
            else foreach (Visual child in children) ReleaseVisualChild(child);
            return true;

            bool IsRange<T>(object? held) where T : class
            {
                // The list of the panel itself has let them go already.
                if (held is not AvaloniaList<T> list) return held is System.Collections.IList;
                if (at < 0 || at + children.Count > list.Count) return false;
                for (int i = 0; i < children.Count; i++)
                    if (!ReferenceEquals(list[at + i], children[i])) return false;
                return true;
            }
        }

        internal void DetachVisualChild(Visual child, int at = -1)
        {
            ReleaseVisualChild(child, at);
            if (ReferenceEquals(child.Parent, this))
                child.SetLogicalParent(null, isKnown: true);
        }

        protected internal virtual void InvalidateMirrorTransform()
        {
            bool parentRtl = _visualParent != null && _visualParent.FlowDirection == FlowDirection.RightToLeft;
            bool selfRtl = FlowDirection == FlowDirection.RightToLeft;
            bool mirror = !BypassFlowDirectionPolicies && (selfRtl != parentRtl);
            if (_hasMirrorTransform != mirror)
                HasMirrorTransform = mirror;
        }

        protected virtual void OnVisualParentChanged(Visual oldParent, Visual newParent)
        {
            InvalidateMirrorTransform();
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == FlowDirectionProperty)
            {
                InvalidateMirrorTransform();
                for (int i = 0; i < VisualCount; i++) VisualAt(i)?.InvalidateMirrorTransform();
            }
        }
    }
}

namespace Avalonia.Interactivity
{

    public partial class RoutedEvent
    {
        /// <summary>The handlers of the classes of this package, for their overrides.</summary>
        private protected readonly Avalonia.Reactive.LightweightSubject<(object, RoutedEventArgs)> _own = new();
        private bool _hasHandlers;

        /// <summary>Whether raising the event reaches anybody.</summary>
        internal bool IsHeard => _hasHandlers || HasRaisedSubscriptions || _routeFinished.HasObservers;
        internal void AddsHandler() => _hasHandlers = true;
        public bool HasRaisedSubscriptions => _raised.HasObservers || _own.HasObservers;

        public IObservable<(object, RoutedEventArgs)> Raised
        {
            get
            {
                Listen(inClass: true);
                return _raised;
            }
        }

        public IObservable<RoutedEventArgs> RouteFinished
        {
            get
            {
                if (_inputKind is >= 0 and < PlainEvents) Avalonia.Input.InputElement.AddFinishInterest(_inputKind);
                return _routeFinished;
            }
        }

        internal void InvokeRaised(object sender, RoutedEventArgs e) => InvokeRaised(sender, e, withOwn: true);
        private void InvokeRaised(object sender, RoutedEventArgs e, bool withOwn)
        {
            if (withOwn) _own.OnNext((sender, e));
            _raised.OnNext((sender, e));
        }
    }

    public partial class Interactive
    {
        /// <summary>The element above, or the owner of a tree of its own, as that of a popup.</summary>
        internal virtual Interactive? InteractiveParent
        {
            get
            {
                for (var above = VisualParent; above != null; above = above.VisualParent) if (above is Interactive one) return one;
                for (var above = Parent; above != null; above = above.Parent) if (above is Interactive one) return one;
                return null;
            }
        }

        /// <summary>An event FerroUI only tells about when asked.</summary>
        private protected virtual void OnHandlerAdded(RoutedEvent routedEvent) { }

        private void AddEventSubscription(RoutedEvent routedEvent, EventSubscription subscription)
        {
            AddSubscription(routedEvent, subscription);
            routedEvent.AddsHandler();
            OnHandlerAdded(routedEvent);
            if (_eventHandlers![routedEvent].Count > 1) return;
            routedEvent.Listen(inClass: false);
            if (routedEvent.InputKind >= 0) UpdateInputInterest();
        }

        public void RemoveHandler(RoutedEvent routedEvent, Delegate handler)
        {
            RemoveSubscription(routedEvent, handler);
            if (routedEvent.InputKind >= 0 && _eventHandlers?.GetValueOrDefault(routedEvent) is { Count: 0 }) UpdateInputInterest();
        }

        public void RaiseEvent(RoutedEventArgs e)
        {
            if (e?.RoutedEvent is { IsHeardInFerro: false, IsHeard: false }) return;
            // One FerroUI alone listens to has no number yet.
            if (e?.RoutedEvent is { IsHeardInFerro: true } heard) heard.Listen(inClass: false);
            if (e?.RoutedEvent is { } routed)
            {
                e.Source ??= this;
                if (routed.InputKind >= 0 && RaiseInput(e) || !routed.IsHeard) return;
            }
            RaiseInNet(e!);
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

namespace Avalonia.Media
{
    public abstract partial class DrawingContext
    {
        public void Dispose() => DisposeCore();
        public void DrawRectangle(IBrush? brush, IPen? pen, Rect rect, double radiusX = 0, double radiusY = 0, BoxShadows boxShadows = default)
            => DrawRectangleCore(brush, pen, new RoundedRect(rect, radiusX, radiusY), boxShadows);
        public void DrawRectangle(IBrush? brush, IPen? pen, RoundedRect rrect, BoxShadows boxShadows = default)
            => DrawRectangleCore(brush, pen, rrect, boxShadows);
        public void DrawEllipse(IBrush? brush, IPen? pen, Rect rect) => DrawEllipseCore(brush, pen, rect);
        public void DrawEllipse(IBrush? brush, IPen? pen, Point center, double radiusX, double radiusY)
            => DrawEllipseCore(brush, pen, new Rect(center.X - radiusX, center.Y - radiusY, radiusX * 2, radiusY * 2));
        public void DrawLine(IPen pen, Point p1, Point p2) => DrawLineCore(pen, p1, p2);
        public void DrawGeometry(IBrush? brush, IPen? pen, Geometry geometry) => DrawGeometryCore(brush, pen, geometry);
        public PushedState PushOpacity(double opacity) { PushOpacityCore(opacity); return new PushedState(this); }
        public PushedState PushClip(Rect clip) { PushClipCore(clip); return new PushedState(this); }
        public PushedState PushTransform(Matrix matrix) { PushTransformCore(matrix); return new PushedState(this); }
        public PushedState PushClip(RoundedRect clip) { PushClipCore(clip); return new PushedState(this); }
        public PushedState PushGeometryClip(Geometry clip) { PushGeometryClipCore(clip); return new PushedState(this); }
        public PushedState PushOpacityMask(IBrush mask, Rect bounds) { PushOpacityMaskCore(mask, bounds); return new PushedState(this); }
        public PushedState PushEffect(IEffect effect, Rect bounds) { PushEffectCore(effect, bounds); return new PushedState(this); }
        public PushedState PushRenderOptions(RenderOptions renderOptions) { PushRenderOptionsCore(renderOptions); return new PushedState(this); }
        public PushedState PushTextOptions(TextOptions textOptions) { PushTextOptionsCore(textOptions); return new PushedState(this); }
        /// <summary>Draws an image that FerroUI has.</summary>
        internal virtual void DrawNativeImage(ulong image, Rect source, Rect destination) { }

        /// <summary>Draws a text of FerroUI, and says how many runs in it an application draws itself.</summary>
        internal virtual unsafe int DrawNativeText(ulong text, Point origin, FerroPaint* foreground) => 0;

        public virtual void DrawText(FormattedText text, Point origin)
        {
            ArgumentNullException.ThrowIfNull(text);
            unsafe { DrawNativeText(text.FerroHandle, origin, null); }
            GC.KeepAlive(text);
        }

        public partial struct PushedState
        {
            private DrawingContext? _context;
            public PushedState(DrawingContext context) { _context = context; }
            public void Dispose()
            {
                var ctx = _context;
                if (ctx != null)
                {
                    _context = null;
                    ctx.PopStateCore();
                }
            }
        }

        internal virtual void PopStateCore() { }
    }

    /// <summary>What a record of a drawing draws or pushes (`drawing.rs`).</summary>
    internal enum FerroDraw : ushort { Rectangle, Ellipse, Line, Geometry, Image, Clip, RoundedClip, GeometryClip, Opacity, OpacityMask, Transform, Effect, RenderOptions, TextOptions, Pop }

    /// <summary>A drawing of FerroUI: what is drawn waits in the ring, and goes when the drawing ends or something else is asked.</summary>
    public sealed unsafe class FerroDrawingContext : DrawingContext
    {
        private readonly long _drawing;
        private bool _isOwn;

        /// <param name="isOwn">Whether the caller ends the drawing, as one into a bitmap or a group.</param>
        internal FerroDrawingContext(long drawing, bool isOwn = false) => (_drawing, _isOwn) = (drawing, isOwn);

        /// <summary>Records a command. An object it draws with may change or go after this, so the record is drawn at once.</summary>
        private void Record(FerroDraw what, ulong known, in FerroPaint fill, in FerroStroke stroke, params ReadOnlySpan<double> numbers)
        {
            if (!FerroNative.IsAvailable) return;
            var ring = FerroSharedRing.GetOrInit();
            ring.EnqueueDraw((ushort)what, _drawing, known, fill, stroke, numbers);
            if ((known | fill.Object | stroke.Object | stroke.Paint.Object) != 0) ring.Flush();
        }

        private void Record(FerroDraw what, params ReadOnlySpan<double> numbers) => Record(what, 0, default, default, numbers);

        protected override void DrawRectangleCore(IBrush? brush, IPen? pen, RoundedRect shape, BoxShadows boxShadows = default)
        {
            Record(FerroDraw.Rectangle, boxShadows.Count == 0 ? 0 : boxShadows.FerroHandle, NativeMedia.Paint(brush), NativeMedia.Stroke(pen), new ReadOnlySpan<double>(&shape, 12));
            GC.KeepAlive(boxShadows._ferro);
        }

        protected override void DrawEllipseCore(IBrush? brush, IPen? pen, Rect rect) => Record(FerroDraw.Ellipse, 0, NativeMedia.Paint(brush), NativeMedia.Stroke(pen), rect.X, rect.Y, rect.Width, rect.Height);
        protected override void DrawLineCore(IPen pen, Point p1, Point p2) => Record(FerroDraw.Line, 0, default, NativeMedia.Stroke(pen), p1.X, p1.Y, p2.X, p2.Y);
        protected override void DrawGeometryCore(IBrush? brush, IPen? pen, Platform.IGeometryImpl geometry) { }
        protected override void DrawGeometryCore(IBrush? brush, IPen? pen, Geometry geometry) { if (geometry != null) Record(FerroDraw.Geometry, geometry.FerroHandle, NativeMedia.Paint(brush), NativeMedia.Stroke(pen)); }
        internal override void DrawNativeImage(ulong image, Rect source, Rect destination)
            => Record(FerroDraw.Image, image, default, default, source.X, source.Y, source.Width, source.Height, destination.X, destination.Y, destination.Width, destination.Height);

        public override void DrawGlyphRun(IBrush? foreground, GlyphRun glyphRun)
        {
            var paint = NativeMedia.Paint(foreground);
            DrawNativeText(glyphRun.FerroHandle, default, &paint);
            GC.KeepAlive(glyphRun);
        }

        internal override int DrawNativeText(ulong text, Point origin, FerroPaint* foreground)
        {
            if (!FerroNative.IsAvailable) return 0;
            FerroSharedRing.FlushIfPending();
            int own = FerroImports.TextDraw(_drawing, text, origin.X, origin.Y, foreground);
            FerroNative.Check(Math.Min(own, 0));
            return own;
        }

        public override void Custom(Rendering.SceneGraph.ICustomDrawOperation custom)
        {
            if (custom is null || !FerroNative.IsAvailable) return;
            FerroSharedRing.FlushIfPending();
            var b = custom.Bounds;
            FerroCustomDrawBridge.EnqueueCustomDraw(_drawing, b.X, b.Y, b.Width, b.Height, custom);
        }

        protected override void PushOpacityCore(double opacity) => Record(FerroDraw.Opacity, opacity);
        protected override void PushClipCore(Rect clip) => Record(FerroDraw.Clip, clip.X, clip.Y, clip.Width, clip.Height);
        protected override void PushClipCore(RoundedRect clip) => Record(FerroDraw.RoundedClip, new ReadOnlySpan<double>(&clip, 12));
        protected override void PushTransformCore(Matrix matrix) => Record(FerroDraw.Transform, matrix.M11, matrix.M12, matrix.M21, matrix.M22, matrix.M31, matrix.M32);
        protected override void PushGeometryClipCore(Geometry clip) => Record(FerroDraw.GeometryClip, clip.FerroHandle, default, default);
        protected override void PushOpacityMaskCore(IBrush mask, Rect bounds) => Record(FerroDraw.OpacityMask, 0, NativeMedia.Paint(mask), default, bounds.X, bounds.Y, bounds.Width, bounds.Height);
        protected override void PushEffectCore(IEffect effect, Rect bounds) => Record(FerroDraw.Effect, NativeMedia.HandleOf(effect), default, default, bounds.X, bounds.Y, bounds.Width, bounds.Height);
        protected override void PushRenderOptionsCore(RenderOptions options)
            => Record(FerroDraw.RenderOptions, (int)options.TextRenderingMode, (int)options.BitmapInterpolationMode, (int)options.EdgeMode, (int)options.BitmapBlendingMode, options.RequiresFullOpacityHandling is { } full ? full ? 1 : 0 : -1);
        protected override void PushTextOptionsCore(TextOptions options) => Record(FerroDraw.TextOptions, (int)options.TextRenderingMode, (int)options.TextHintingMode, (int)options.BaselinePixelAlignment);

        protected override void PopOpacityCore() => PopStateCore();
        protected override void PopClipCore() => PopStateCore();
        protected override void PopGeometryClipCore() => PopStateCore();
        protected override void PopOpacityMaskCore() => PopStateCore();
        protected override void PopTransformCore() => PopStateCore();
        protected override void PopRenderOptionsCore() => PopStateCore();
        protected override void PopTextOptionsCore() => PopStateCore();
        protected override void PopEffectCore() => PopStateCore();
        internal override void PopStateCore() => Record(FerroDraw.Pop);

        protected override void DisposeCore()
        {
            FerroSharedRing.FlushIfPending();
            if (_isOwn) FerroImports.DrawingEnd(_drawing);
            _isOwn = false;
        }
    }

    /// <summary>
    /// Runtime implementation of `ImmediateDrawingContext` with zero-allocation thread-local
    /// pooling for live `ICustomDrawOperation.Render(ImmediateDrawingContext)` calls.
    /// </summary>
    public sealed partial class ImmediateDrawingContext
    {
        [ThreadStatic]
        private static ImmediateDrawingContext? s_tlsInstance;

        private nint _skCanvasPtr;
        private double _currentOpacity = 1.0;

#pragma warning disable CA2255
        [System.Runtime.CompilerServices.ModuleInitializer]
        internal static void RegisterCustomDrawDispatchers()
        {
            FerroCustomDrawBridge.RenderDispatcher = static (opObj, skCanvasPtr, opacity) =>
            {
                if (opObj is Rendering.SceneGraph.ICustomDrawOperation op)
                {
                    var ctx = Rent(skCanvasPtr, opacity);
                    try
                    {
                        op.Render(ctx);
                    }
                    finally
                    {
                        Return(ctx);
                    }
                }
            };
            FerroCustomDrawBridge.HitTestDispatcher = static (opObj, x, y) =>
                opObj is Rendering.SceneGraph.ICustomDrawOperation op && op.HitTest(new Point(x, y));
            FerroCustomDrawBridge.DisposeDispatcher = static opObj =>
            {
                if (opObj is IDisposable d) d.Dispose();
            };
        }
#pragma warning restore CA2255

        internal static ImmediateDrawingContext Rent(nint skCanvasPtr, double currentOpacity)
        {
            var inst = s_tlsInstance;
            if (inst != null)
            {
                s_tlsInstance = null;
                inst._skCanvasPtr = skCanvasPtr;
                inst._currentOpacity = currentOpacity;
                return inst;
            }
            return new ImmediateDrawingContext { _skCanvasPtr = skCanvasPtr, _currentOpacity = currentOpacity };
        }

        internal static void Return(ImmediateDrawingContext ctx)
        {
            ctx._skCanvasPtr = IntPtr.Zero;
            ctx._currentOpacity = 1.0;
            s_tlsInstance ??= ctx;
        }

        public object? TryGetFeature(Type type)
            => type != null ? FerroCustomDrawBridge.ResolveFeature(type, _skCanvasPtr, _currentOpacity) : null;
    }
}
