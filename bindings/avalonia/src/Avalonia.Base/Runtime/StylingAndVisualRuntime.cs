#nullable enable
using System;
using System.Collections;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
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

namespace Avalonia
{
    public partial class AvaloniaLocator
    {
        private readonly ConcurrentDictionary<Type, Func<object?>> _registry = new();
        private readonly IAvaloniaDependencyResolver? _parent;

        static AvaloniaLocator()
        {
            var root = new AvaloniaLocator();
            CurrentMutable = root;
            Current = root;
        }

        public AvaloniaLocator() { }
        public AvaloniaLocator(IAvaloniaDependencyResolver? parentScope) { _parent = parentScope; }

        public object? GetService(Type t)
        {
            if (_registry.TryGetValue(t, out var factory))
                return factory();
            return _parent?.GetService(t);
        }

        public RegistrationHelper<T> Bind<T>() => new(this);
        public AvaloniaLocator BindToSelf<T>(T constant) { _registry[typeof(T)] = () => constant; return this; }
        public AvaloniaLocator BindToSelfSingleton<T>() where T : class, new()
        {
            T? instance = null;
            _registry[typeof(T)] = () => instance ??= new T();
            return this;
        }

        public static IDisposable EnterScope()
        {
            var prev = CurrentMutable;
            var next = new AvaloniaLocator(Current);
            CurrentMutable = next;
            Current = next;
            return new ScopeLease(prev);
        }

        private sealed class ScopeLease(AvaloniaLocator prev) : IDisposable
        {
            public void Dispose() { CurrentMutable = prev; Current = prev; }
        }

        public partial class RegistrationHelper<TService>
        {
            private readonly AvaloniaLocator _locator;
            public RegistrationHelper(AvaloniaLocator locator) { _locator = locator; }
            public AvaloniaLocator ToConstant<TImpl>(TImpl constant) where TImpl : TService { _locator._registry[typeof(TService)] = () => constant; return _locator; }
            public AvaloniaLocator ToFunc<TImlp>(Func<TImlp> func) where TImlp : TService { _locator._registry[typeof(TService)] = () => func(); return _locator; }
            public AvaloniaLocator ToLazy<TImlp>(Func<TImlp> func) where TImlp : TService
            {
                var lazy = new Lazy<TImlp>(func);
                _locator._registry[typeof(TService)] = () => lazy.Value;
                return _locator;
            }
            public AvaloniaLocator ToSingleton<TImpl>() where TImpl : class, TService, new()
            {
                TImpl? inst = null;
                _locator._registry[typeof(TService)] = () => inst ??= new TImpl();
                return _locator;
            }
            public AvaloniaLocator ToTransient<TImpl>() where TImpl : class, TService, new()
            {
                _locator._registry[typeof(TService)] = () => new TImpl();
                return _locator;
            }
        }
    }

    public static partial class LocatorExtensions
    {
        public static T? GetService<T>(this IAvaloniaDependencyResolver resolver)
            => resolver is null ? default : (T?)resolver.GetService(typeof(T));

        public static object GetRequiredService(this IAvaloniaDependencyResolver resolver, Type t)
        {
            if (resolver is null) throw new ArgumentNullException(nameof(resolver));
            return resolver.GetService(t) ?? throw new InvalidOperationException($"Unable to locate '{t}'.");
        }

        public static T GetRequiredService<T>(this IAvaloniaDependencyResolver resolver)
            => (T)GetRequiredService(resolver, typeof(T));
    }

    public partial class StyledElement
    {
        private static readonly AvaloniaList<ILogical> s_emptyLogical = new();
        private Classes? _classes;
        private AvaloniaList<ILogical>? _logicalChildren;
        private IResourceDictionary? _resources;
        private Styles? _styles;
        private StyledElement? _parent;
        private AvaloniaObject? _templatedParent;
        private ILogicalRoot? _logicalRoot;
        private int _initCount;
        private bool _isInitialized;
        private bool _applyingStyling;
        private bool _stylesApplied;
        private bool _themeDirty;
        private ControlTheme? _appliedTheme;
        private bool _appliedThemeIsImplicit;
        private ControlTheme? _appliedTemplatedParentTheme;
        private List<StyleAttachment>? _primaryThemeAttachments;
        private List<StyleAttachment>? _templatedParentThemeAttachments;
        private List<StyleAttachment>? _styleAttachments;
        private string? _name;

        public StyledElement()
        {
            if (this is ILogicalRoot lr)
                _logicalRoot = lr;
        }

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
                if (((ILogical)this).IsAttachedToLogicalTree && _initCount == 0)
                    throw new InvalidOperationException("Cannot set Name after control has been added to logical tree.");
                var old = _name;
                _name = value;
                SetDirectStoreValue(NameProperty, value);
                RaisePropertyChanged(NameProperty, old!, value!);
            }
        }

        public object? DataContext
        {
            get
            {
                if (IsSet(DataContextProperty)) return GetValue(DataContextProperty);
                return DataContextParent?.DataContext;
            }
            set => SetValue(DataContextProperty, value);
        }

        /// <summary>The element whose data this one has without its own.</summary>
        internal StyledElement? DataContextParent => InheritanceParent as StyledElement ?? _parent ?? (this as Visual)?.VisualParent as StyledElement;

        public StyledElement? Parent => _parent;
        ILogical? ILogical.LogicalParent => _parent;
        IAvaloniaReadOnlyList<ILogical> ILogical.LogicalChildren => LogicalChildren;
        protected internal IAvaloniaList<ILogical> LogicalChildren => _logicalChildren ??= CreateLogicalChildren();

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
        public Type StyleKey => StyleKeyOverride;
        protected virtual Type StyleKeyOverride => GetType();

        private static readonly System.Collections.Concurrent.ConcurrentDictionary<string, StyledProperty<bool>> s_classProperties = new(StringComparer.Ordinal);

        internal static StyledProperty<bool> GetOrCreateClassProperty(string className)
        {
            return s_classProperties.GetOrAdd(className, static name =>
            {
                var prop = AvaloniaProperty.Register<StyledElement, bool>("Classes." + name);
                prop.Changed.AddClassHandler<StyledElement>((se, e) =>
                {
                    if (e.NewValue is true)
                    {
                        se.ClassList.Add(name);
                    }
                    else
                    {
                        se.ClassList.Remove(name);
                    }
                });
                return prop;
            });
        }

        public IResourceDictionary Resources
        {
            get => _resources ??= new ResourceDictionary(this);
            set
            {
                if (ReferenceEquals(_resources, value)) return;
                _resources?.RemoveOwner(this);
                _resources = value;
                _resources?.AddOwner(this);
            }
        }

        public Styles Styles => _styles ??= new Styles(this);
        bool IStyleHost.IsStylesInitialized => _styles != null;
        IStyleHost? IStyleHost.StylingParent => GetStylingParentCore();

        internal virtual IStyleHost? GetStylingParentCore()
        {
            return InheritanceParent as IStyleHost ?? _parent ?? (this as Visual)?.VisualParent as IStyleHost;
        }

        public ControlTheme? Theme { get => GetValue(ThemeProperty); set => SetValue(ThemeProperty, value); }
        private ThemeVariant? _localThemeVariant;
        public ThemeVariant ActualThemeVariant => _localThemeVariant ?? _parent?.ActualThemeVariant ?? OuterThemeVariant ?? ThemeVariant.Default;

        /// <summary>The variant of what is around the root of a tree: the one of the application.</summary>
        private protected virtual ThemeVariant? OuterThemeVariant => null;

        /// <summary>Gives the element and what is in it the variant it asks for, the one around it for none.</summary>
        internal void SetLocalThemeVariant(ThemeVariant? variant)
        {
            _localThemeVariant = variant == ThemeVariant.Default ? null : variant;
            RaiseActualThemeVariantChanged();
        }

        public event EventHandler? DataContextChanged;
        /// <summary>For the bindings, which take the data after those who hear of it.</summary>
        internal event EventHandler? DataContextSet;
        public event EventHandler? ActualThemeVariantChanged;
        public event EventHandler? Initialized;
        public event EventHandler<LogicalTreeAttachmentEventArgs>? AttachedToLogicalTree;
        public event EventHandler<LogicalTreeAttachmentEventArgs>? DetachedFromLogicalTree;
        public event EventHandler<ResourcesChangedEventArgs>? ResourcesChanged;

        private AvaloniaList<ILogical> CreateLogicalChildren()
        {
            var list = new AvaloniaList<ILogical>(2) { ResetBehavior = ResetBehavior.Remove };
            list.CollectionChanged += LogicalChildrenCollectionChanged;
            return list;
        }

        protected virtual void LogicalChildrenCollectionChanged(object? sender, System.Collections.Specialized.NotifyCollectionChangedEventArgs e)
        {
            if (e.OldItems != null)
            {
                foreach (var item in e.OldItems)
                {
                    if (item is StyledElement oldSe)
                    {
                        if (ReferenceEquals(oldSe._parent, this))
                            oldSe.SetLogicalParent(null);
                        else if (oldSe._logicalRoot != null && oldSe is not ILogicalRoot)
                            ((ILogical)oldSe).NotifyDetachedFromLogicalTree(new LogicalTreeAttachmentEventArgs(oldSe._logicalRoot, oldSe, this));
                    }
                    else if (item is ISetLogicalParent slp && ReferenceEquals(((ILogical)item).LogicalParent, this))
                    {
                        slp.SetParent(null);
                    }
                }
            }
            if (e.NewItems != null)
            {
                var myRoot = GetLogicalRoot();
                foreach (var item in e.NewItems)
                {
                    if (item is StyledElement newSe)
                    {
                        if (newSe._parent == null)
                            newSe.SetLogicalParent(this);
                        else if (myRoot != null && !((ILogical)newSe).IsAttachedToLogicalTree)
                            ((ILogical)newSe).NotifyAttachedToLogicalTree(new LogicalTreeAttachmentEventArgs(myRoot, newSe, this));
                    }
                    else if (item is ISetLogicalParent slp)
                    {
                        if (((ILogical)item).LogicalParent == null)
                            slp.SetParent(this);
                    }
                }
            }
        }

        internal ILogicalRoot? GetLogicalRoot()
        {
            if (_logicalRoot != null) return _logicalRoot;
            if (this is ILogicalRoot selfRoot) return selfRoot;
            return _parent?.GetLogicalRoot();
        }

        bool ILogical.IsAttachedToLogicalTree => _logicalRoot != null || this is ILogicalRoot;

        /// <summary>As <c>OnOwnPropertyChanged</c>, for <see cref="OnAttachedToLogicalTree"/>.</summary>
        private protected virtual void OnOwnAttachedToLogicalTree() { }

        void ILogical.NotifyAttachedToLogicalTree(LogicalTreeAttachmentEventArgs e)
        {
            if (this is not ILogicalRoot && _parent == null)
                throw new InvalidOperationException($"Cannot attach element '{GetType().Name}' with null LogicalParent to logical tree.");
            if (_logicalRoot != null && this is not ILogicalRoot) return;
            _logicalRoot = e.Root;

            if (_initCount == 0)
            {
                ApplyStyling();
                InitializeIfNeeded();
            }

            OnOwnAttachedToLogicalTree();
            OnAttachedToLogicalTree(e);
            AttachedToLogicalTree?.Invoke(this, e);
            OnOwnAttachCompleted();

            if (_logicalChildren != null && _logicalChildren.Count > 0)
            {
                int count = _logicalChildren.Count;
                if (count == 1)
                {
                    var child = _logicalChildren[0];
                    if (!child.IsAttachedToLogicalTree)
                        child.NotifyAttachedToLogicalTree(e);
                }
                else
                {
                    // Zero-alloc fast path when OnAttachedToLogicalTree doesn't mutate _logicalChildren
                    for (int i = 0; i < _logicalChildren.Count; i++)
                    {
                        var child = _logicalChildren[i];
                        if (!child.IsAttachedToLogicalTree)
                            child.NotifyAttachedToLogicalTree(e);
                    }
                }
            }
        }

        /// <summary>The element is in the tree, and its bindings to what is around it have their values.</summary>
        private protected virtual void OnOwnAttachCompleted() { }

        void ILogical.NotifyDetachedFromLogicalTree(LogicalTreeAttachmentEventArgs e)
        {
            if (_logicalRoot == null) return;
            if (this is not ILogicalRoot)
                _logicalRoot = null;

            DetachStylesOnly();

            OnDetachedFromLogicalTree(e);
            DetachedFromLogicalTree?.Invoke(this, e);

            if (_logicalChildren != null && _logicalChildren.Count > 0)
            {
                for (int i = 0; i < _logicalChildren.Count; i++)
                {
                    var child = _logicalChildren[i];
                    if (child.IsAttachedToLogicalTree)
                        child.NotifyDetachedFromLogicalTree(e);
                }
            }
        }

        protected virtual void OnAttachedToLogicalTree(LogicalTreeAttachmentEventArgs e) { }
        protected virtual void OnDetachedFromLogicalTree(LogicalTreeAttachmentEventArgs e) { }

        /// <summary>Set while this class keeps the .NET lists of children after FerroUI changed its own (the child of a
        /// decorator, the children of a panel, a template): the change is not made in FerroUI a second time.</summary>
        [ThreadStatic] private static int s_adopting;
        private protected static bool IsAdopting => s_adopting > 0;

        internal readonly ref struct AdoptionScope
        {
            public AdoptionScope() => s_adopting++;
            public void Dispose() => s_adopting--;
        }

        internal void AdoptLogicalChild(StyledElement child)
        {
            using (new AdoptionScope()) LogicalChildren.Add(child);
        }

        internal void ReleaseLogicalChild(StyledElement child, int at = -1)
        {
            if (_logicalChildren == null) return;
            using (new AdoptionScope()) RemoveFrom(_logicalChildren, child, at);
        }

        /// <summary>Takes a child out of a list, where it is likely at <paramref name="at"/>: a search for each child of a panel
        /// takes the square of their number.</summary>
        private protected static void RemoveFrom<T>(AvaloniaList<T> list, T child, int at) where T : class
        {
            if ((uint)at < (uint)list.Count && ReferenceEquals(list[at], child)) list.RemoveAt(at);
            else list.Remove(child);
        }

        internal void SetLogicalParent(StyledElement? parent)
        {
            if (ReferenceEquals(_parent, parent)) return;
            if (s_adopting == 0 && this is Visual && FerroNative.IsAvailable)
            {
                var h = FerroHandle;
                var ph = parent is Visual ? parent.FerroHandle : 0;
                if (h != 0 && (ph != 0 || parent == null)) FerroElementBridge.SetLogicalParent(h, ph);
            }
            var oldParent = _parent;
            bool hasOwnDc = IsSet(DataContextProperty);
            ulong dcBit = DataContextProperty.InheritedBit;
            object? oldDc = hasOwnDc
                ? null
                : (dcBit != 0 && (_effectiveInheritedMask & dcBit) == 0 && (this is not Visual v0 || v0.VisualParent == null) ? null : DataContext);

            if (parent == null)
            {
                var prevRoot = _logicalRoot;
                _parent = null;
                InheritanceParent = null;

                if (prevRoot != null && this is not ILogicalRoot)
                {
                    var args = new LogicalTreeAttachmentEventArgs(prevRoot, this, oldParent);
                    ((ILogical)this).NotifyDetachedFromLogicalTree(args);
                }

                RaisePropertyChanged(ParentProperty, oldParent!, null!);

                if (!hasOwnDc && !Equals(oldDc, DataContext))
                    RaiseDataContext3Phase();
                return;
            }

            _parent = parent;
            // What a presenter shows inherits from the presenter, whose control is the parent.
            InheritanceParent ??= parent;

            if (!hasOwnDc)
            {
                object? newDc = (dcBit != 0 && (_effectiveInheritedMask & dcBit) == 0 && (this is not Visual v1 || v1.VisualParent == null)) ? null : DataContext;
                if (!Equals(oldDc, newDc))
                    RaiseDataContext3Phase();
            }

            var root = parent.GetLogicalRoot();
            if (root != null && this is not ILogicalRoot)
            {
                var args = new LogicalTreeAttachmentEventArgs(root, this, parent);
                ((ILogical)this).NotifyAttachedToLogicalTree(args);
            }

            RaisePropertyChanged(ParentProperty, oldParent!, parent);

            bool hasAnyListenerOrChild = ResourcesChanged != null
                || (_logicalChildren != null && _logicalChildren.Count > 0)
                || (this is Visual vv && vv.HasVisualChildren);
            if (hasAnyListenerOrChild && HasAnyAncestorResources(parent))
                ((ILogical)this).NotifyResourcesChanged(ResourcesChangedEventArgs.Create());
        }

        private static bool HasAnyAncestorResources(StyledElement? node)
        {
            for (var cur = node; cur != null; cur = cur._parent)
            {
                if (((IResourceNode)cur).HasResources) return true;
                if (((IStyleHost)cur).StylingParent is IResourceNode sp && sp.HasResources) return true;
            }
            return false;
        }

        protected virtual void OnDataContextBeginUpdate() { }
        protected virtual void OnDataContextChanged(EventArgs e) => DataContextChanged?.Invoke(this, e);
        protected virtual void OnDataContextEndUpdate() { }

        internal void RaiseDataContext3Phase()
        {
            var targets = new List<StyledElement>(4);
            CollectDataContextTargets(this, targets, isRoot: true);

            for (int i = 0; i < targets.Count; i++)
                targets[i].OnDataContextBeginUpdate();
            for (int i = 0; i < targets.Count; i++)
            {
                targets[i].OnDataContextChanged(EventArgs.Empty);
                targets[i].DataContextSet?.Invoke(targets[i], EventArgs.Empty);
            }
            for (int i = targets.Count - 1; i >= 0; i--)
                targets[i].OnDataContextEndUpdate();
        }

        private static void CollectDataContextTargets(StyledElement node, List<StyledElement> targets, bool isRoot)
        {
            if (!isRoot && node.IsSet(DataContextProperty)) return;
            targets.Add(node);
            // What inherits from the element: its logical children and the parts of its template.
            for (int i = 0; i < node.InheritanceChildCount; i++)
                if (node.InheritanceChildAt(i) is StyledElement child)
                    CollectDataContextTargets(child, targets, isRoot: false);
        }

        internal void RaiseDataContextChanged() => RaiseDataContext3Phase();

        /// <summary>Takes the values that are inherited from an element that is no logical parent.</summary>
        internal void InheritFrom(StyledElement? parent)
        {
            if (ReferenceEquals(InheritanceParent, parent)) return;
            var before = DataContext;
            InheritanceParent = parent;
            if (!IsSet(DataContextProperty) && !Equals(before, DataContext)) RaiseDataContext3Phase();
        }

        /// <summary>Tells the element and what is in it, the parts of templates too, that the variant around it is another one.</summary>
        internal void RaiseActualThemeVariantChanged()
        {
            ActualThemeVariantChanged?.Invoke(this, EventArgs.Empty);
            for (int i = 0; i < InheritanceChildCount; i++)
                if (InheritanceChildAt(i) is StyledElement { _localThemeVariant: null } child) child.RaiseActualThemeVariantChanged();
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == DataContextProperty && change.Priority != BindingPriority.Inherited)
            {
                RaiseDataContext3Phase();
            }
            else if (change.Property == ThemeProperty)
            {
                if (!_applyingStyling)
                {
                    DetachPrimaryThemeAndNotifyTemplateChildren();
                    _themeDirty = true;
                    // FerroUI lays out without asking .NET for its styles first: an element that is shown has them now.
                    if (this is Visual { VisualRoot: not null }) EnsureStylingUpToDate();
                }
            }
            else if (change.Property.IsClass)
            {
                var clsName = change.Property.Name["Classes.".Length..];
                if (change.NewValue is true)
                {
                    ClassList.Add(clsName);
                }
                else
                {
                    ClassList.Remove(clsName);
                }
            }
        }

        public bool ApplyStyling()
        {
            if (_initCount > 0) return false;
            if (_applyingStyling) return true;
            _applyingStyling = true;
            try
            {
                ApplyPrimaryThemeIfNeeded();
                ApplyTemplatedParentThemeIfNeeded();

                if (!_stylesApplied)
                {
                    _stylesApplied = true;
                    AttachAncestorStyles();
                    // A style may have set ThemeProperty — immediately apply it during initial styling pass!
                    if (!ReferenceEquals(Theme, _appliedTheme))
                        ApplyPrimaryThemeIfNeeded();
                }
                else if (_themeDirty)
                {
                    ApplyPrimaryThemeIfNeeded();
                }

                return true;
            }
            finally
            {
                _applyingStyling = false;
            }
        }

        internal void EnsureStylingUpToDate()
        {
            if (_initCount > 0 || _isOfFerro) return;
            if (!_stylesApplied || _themeDirty || !ReferenceEquals(GetExpectedTemplatedParentTheme(), _appliedTemplatedParentTheme))
                ApplyStyling();
        }

        private ControlTheme? GetExpectedTemplatedParentTheme()
            => _templatedParent is StyledElement tp ? tp._appliedTheme : null;

        private void ApplyPrimaryThemeIfNeeded()
        {
            ControlTheme? desired = Theme;
            bool isImplicit = false;
            if (desired == null && ControlTheme.s_anyCreated)
            {
                if (TryFindResource(StyleKey, ActualThemeVariant, out var res) && res is ControlTheme ct)
                {
                    desired = ct;
                    isImplicit = true;
                }
            }

            if (ReferenceEquals(desired, _appliedTheme) && !_themeDirty)
                return;

            DetachPrimaryThemeAndNotifyTemplateChildren();
            _appliedTheme = desired;
            _appliedThemeIsImplicit = isImplicit;
            _themeDirty = false;

            if (_appliedTheme != null)
            {
                _primaryThemeAttachments ??= new List<StyleAttachment>(4);
                _appliedTheme.AttachPrimaryTo(this, _primaryThemeAttachments);
            }

            RefreshTemplatedChildrenTheme();
        }

        private void ApplyTemplatedParentThemeIfNeeded()
        {
            var expected = GetExpectedTemplatedParentTheme();
            if (ReferenceEquals(expected, _appliedTemplatedParentTheme))
                return;

            DetachAttachments(_templatedParentThemeAttachments);
            _appliedTemplatedParentTheme = expected;
            if (expected != null)
            {
                _templatedParentThemeAttachments ??= new List<StyleAttachment>(4);
                expected.AttachChildStylesToTemplateChild(this, _templatedParentThemeAttachments);
            }
        }

        private void DetachPrimaryThemeAndNotifyTemplateChildren()
        {
            DetachAttachments(_primaryThemeAttachments);
            _appliedTheme = null;
            _appliedThemeIsImplicit = false;
            DetachTemplatedChildrenTheme();
        }

        private void DetachTemplatedChildrenTheme()
        {
            if (this is not Visual v || !v.HasVisualChildren) return;
            VisitTemplateDescendants(v, this, static child =>
            {
                DetachAttachments(child._templatedParentThemeAttachments);
                child._appliedTemplatedParentTheme = null;
            });
        }

        private void RefreshTemplatedChildrenTheme()
        {
            if (this is not Visual v || !v.HasVisualChildren) return;
            VisitTemplateDescendants(v, this, static child =>
            {
                child.ApplyTemplatedParentThemeIfNeeded();
            });
        }

        private static void VisitTemplateDescendants(Visual root, StyledElement owner, Action<StyledElement> action)
        {
            if (!root.HasVisualChildren) return;
            var children = root.VisualChildren;
            for (int i = 0; i < children.Count; i++)
            {
                var c = children[i];
                if (ReferenceEquals(c.TemplatedParent, owner))
                    action(c);
                if (c.HasVisualChildren)
                    VisitTemplateDescendants(c, owner, action);
            }
        }

        private void AttachAncestorStyles()
        {
            // Zero-allocation pre-scan: skip list & attachment allocations when no ancestor host defines styles.
            IStyleHost? singleHost = null;
            int hostCount = 0;
            for (IStyleHost? cur = this; cur != null; cur = cur.StylingParent)
            {
                if (cur.IsStylesInitialized && cur.Styles.Count > 0)
                {
                    singleHost = cur;
                    hostCount++;
                }
            }
            if (hostCount == 0) return;

            _styleAttachments ??= new List<StyleAttachment>(4);
            if (hostCount == 1)
            {
                singleHost!.Styles.TryAttachAll(this, _styleAttachments);
                return;
            }

            var hosts = new List<IStyleHost>(hostCount);
            for (IStyleHost? cur = this; cur != null; cur = cur.StylingParent)
            {
                if (cur.IsStylesInitialized && cur.Styles.Count > 0)
                    hosts.Add(cur);
            }
            // Attach from root-most host down to self so nearer/later styles win
            for (int i = hosts.Count - 1; i >= 0; i--)
                hosts[i].Styles.TryAttachAll(this, _styleAttachments);
        }

        internal void AttachAdditionalStyles(IReadOnlyList<IStyle> styles)
        {
            if (_initCount > 0 || !_stylesApplied) return;
            _styleAttachments ??= new List<StyleAttachment>(4);
            for (int i = 0; i < styles.Count; i++)
                Styles.AttachGenericIStyle(styles[i], this, _styleAttachments);

            // Propagate to logical and visual children
            HashSet<StyledElement>? visited = null;
            if (_logicalChildren != null && _logicalChildren.Count > 0)
            {
                visited = new HashSet<StyledElement>();
                for (int i = 0; i < _logicalChildren.Count; i++)
                {
                    if (_logicalChildren[i] is StyledElement child && visited.Add(child))
                        child.AttachAdditionalStyles(styles);
                }
            }
            if (this is Visual v && v.HasVisualChildren)
            {
                visited ??= new HashSet<StyledElement>();
                var vc = v.VisualChildren;
                for (int i = 0; i < vc.Count; i++)
                {
                    if (vc[i] is StyledElement child && visited.Add(child))
                        child.AttachAdditionalStyles(styles);
                }
            }
        }

        internal void DetachStylesOnly()
        {
            DetachAttachments(_styleAttachments);
            _stylesApplied = false;
        }

        internal void AttachStyleForTest(Style style)
        {
            _styleAttachments ??= new List<StyleAttachment>(2);
            style.TryAttach(this, StyleFrameKind.Style, _styleAttachments);
        }

        private static void DetachAttachments(List<StyleAttachment>? list)
        {
            if (list == null || list.Count == 0) return;
            var snapshot = list.ToArray();
            list.Clear();
            for (int i = 0; i < snapshot.Length; i++)
                snapshot[i].Detach();
        }

        void IStyleHost.StylesAdded(IReadOnlyList<IStyle> styles)
        {
            if (styles == null || styles.Count == 0) return;
            if (_stylesApplied)
                AttachAdditionalStyles(styles);
            else
            {
                HashSet<StyledElement>? visited = null;
                if (_logicalChildren != null && _logicalChildren.Count > 0)
                {
                    visited = new HashSet<StyledElement>();
                    for (int i = 0; i < _logicalChildren.Count; i++)
                    {
                        if (_logicalChildren[i] is StyledElement child && visited.Add(child))
                            child.AttachAdditionalStyles(styles);
                    }
                }
                if (this is Visual v && v.HasVisualChildren)
                {
                    visited ??= new HashSet<StyledElement>();
                    var vc = v.VisualChildren;
                    for (int i = 0; i < vc.Count; i++)
                    {
                        if (vc[i] is StyledElement child && visited.Add(child))
                            child.AttachAdditionalStyles(styles);
                    }
                }
            }
        }

        void IStyleHost.StylesRemoved(IReadOnlyList<IStyle> styles)
        {
            // Re-evaluate styles on subtree if needed
            InvalidateSubtreeStyles();
        }

        private void InvalidateSubtreeStyles()
        {
            if (_stylesApplied)
            {
                DetachStylesOnly();
                ApplyStyling();
            }
            if (_logicalChildren != null)
            {
                for (int i = 0; i < _logicalChildren.Count; i++)
                    if (_logicalChildren[i] is StyledElement child)
                        child.InvalidateSubtreeStyles();
            }
        }

        bool IResourceNode.HasResources
            => (_resources != null && _resources.HasResources) || (_styles != null && ((IResourceNode)_styles).HasResources);

        void IResourceHost.NotifyHostedResourcesChanged(ResourcesChangedEventArgs e)
            => ((ILogical)this).NotifyResourcesChanged(e);

        void ILogical.NotifyResourcesChanged(ResourcesChangedEventArgs e)
        {
            ResourcesChanged?.Invoke(this, e);
            if (_logicalChildren != null)
            {
                for (int i = 0; i < _logicalChildren.Count; i++)
                    _logicalChildren[i].NotifyResourcesChanged(e);
            }
            if (this is Visual v && v.HasVisualChildren)
            {
                var vc = v.VisualChildren;
                // The logical children among them have heard of it. Asking each for its parent takes no search.
                for (int i = 0; i < vc.Count; i++)
                    if (!ReferenceEquals(vc[i].Parent, this)) ((ILogical)vc[i]).NotifyResourcesChanged(e);
            }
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

        public bool TryFindResource(object key, ThemeVariant? theme, out object? value)
        {
            theme ??= ActualThemeVariant;
            // One way up: to what the element inherits from. A key that is nowhere is looked for once at every step.
            for (IStyleHost? host = this; host != null; host = host.StylingParent)
            {
                if (host is StyledElement element)
                {
                    if (element.TryGetResource(key, theme, out value)) return true;
                }
                // The application, which is above every window.
                else if (host is IResourceNode node) return node.TryGetResource(key, theme, out value);
            }
            return FerroAppResourceRegistry.TryGetGlobalResource(key, theme, out value);
        }

        public bool TryGetResource(object key, ThemeVariant? theme, out object? value)
        {
            var effectiveTheme = theme ?? ActualThemeVariant;
            if (_resources != null && _resources.TryGetResource(key, effectiveTheme, out value))
                return true;
            if (_styles != null && _styles.TryGetResource(key, effectiveTheme, out value))
                return true;
            value = null;
            return false;
        }

        public virtual void BeginInit() => _initCount++;

        public virtual void EndInit()
        {
            if (_initCount == 0)
                throw new InvalidOperationException("EndInit called without matching BeginInit.");
            _initCount--;
            if (_initCount == 0)
            {
                if (((ILogical)this).IsAttachedToLogicalTree)
                    ApplyStyling();
                InitializeIfNeeded();
            }
        }

        protected void InitializeIfNeeded()
        {
            if (_initCount == 0 && !_isInitialized)
            {
                _isInitialized = true;
                OnInitialized();
            }
        }

        protected virtual void OnInitialized() => Initialized?.Invoke(this, EventArgs.Empty);

        void ISetLogicalParent.SetParent(ILogical? parent) => SetLogicalParent(parent as StyledElement);
        void ISetInheritanceParent.SetParent(AvaloniaObject? parent) => InheritanceParent = parent;
    }

    internal static class FerroAppResourceRegistry
    {
        public static Func<object, ThemeVariant?, (bool Found, object? Value)>? GlobalLookup;
        public static bool TryGetGlobalResource(object key, ThemeVariant? theme, out object? value)
        {
            if (GlobalLookup != null)
            {
                var (found, v) = GlobalLookup(key, theme);
                if (found) { value = v; return true; }
            }
            value = null;
            return false;
        }
    }

    public partial class Visual : IFerroElement
    {
        private AvaloniaList<Visual>? _visualChildren;
        private Visual? _visualParent;
        private Visual? _visualRoot;
        private System.Runtime.InteropServices.GCHandle _weak;
        private FerroHooks _hooks;
        internal ulong NativePanelParentHandle;
        internal Avalonia.Media.VisualOptions? Options;
        private bool _isInPopup;

        private static readonly ConcurrentDictionary<Type, FerroHooks> s_hooks = new();

        /// <summary>The members of the layout and of the drawing a class of an application overrides.</summary>
        private static FerroHooks HooksOf(Type type) => s_hooks.GetOrAdd(type, static t =>
        {
            if (OwnAssemblies.Contains(t)) return FerroHooks.None;
            var hooks = FerroHooks.None;
            if (Overrides(t, "MeasureOverride", typeof(Size))) hooks |= FerroHooks.Measure;
            if (Overrides(t, "ArrangeOverride", typeof(Size))) hooks |= FerroHooks.Arrange;
            if (Overrides(t, "Render", typeof(DrawingContext))) hooks |= FerroHooks.Render;
            if (Overrides(t, "OnMeasureInvalidated")) hooks |= FerroHooks.MeasureInvalidated;
            if (Overrides(t, "OnApplyTemplate", null)) hooks |= FerroHooks.Template;
            if (Overrides(t, "OnPropertyChanged", typeof(AvaloniaPropertyChangedEventArgs)) || Overrides(t, "OnSizeChanged", null)) hooks |= FerroHooks.Bounds;
            if (Avalonia.Input.InputElement.OverridesInput(t)) hooks |= FerroHooks.Input;
            for (var owner = t.BaseType; owner != null && owner != typeof(Visual); owner = owner.BaseType)
                if (ElementMembers.Of(owner.Name) is { } members && Array.Exists(members, name => Overrides(t, name))) hooks |= FerroHooks.Members;
            return hooks;
        });

        private protected static bool Overrides(Type type, string member, params Type[]? parameters)
        {
            const BindingFlags Flags = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;
            var method = parameters is null ? type.GetMethod(member, Flags) : type.GetMethod(member, Flags, null, parameters, null);
            return method?.DeclaringType is { } declaring && !OwnAssemblies.Contains(declaring);
        }

        protected override void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            var type = GetType();
            var hooks = HooksOf(type);
            if (!s_reporting.TryGetValue(type, out bool reports))
            {
                s_reporting[type] = reports = ReportProperties(type);
                if (!OwnAssemblies.Contains(type)) FerroClasses.SetStyleKey(type, StyleKey);
            }
            AvaloniaProperty.SendDefaults(this, type);
            if (BoundsProperty is { HasChangedObservers: true }) hooks |= FerroHooks.Bounds;
            if (hooks != FerroHooks.None || reports) RequestHooks(handle, hooks);
        }

        private static readonly ConcurrentDictionary<Type, bool> s_reporting = new();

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
        private Visual? _popupHost;

        /// <summary>Puts an element FerroUI made and shows itself under this one, for who walks the tree.</summary>
        internal void ShowOwn(Visual child)
        {
            if (child._visualParent is null && !ReferenceEquals(child, this)) using (new AdoptionScope()) VisualChildren.Add(child);
        }

        private void LeaveHost(Visual host)
        {
            _popupHost = null;
            using (new AdoptionScope())
            {
                host.VisualChildren.Remove(this);
                if (host._visualParent is { } above && host.VisualChildren.Count == 0) above.VisualChildren.Remove(host);
            }
        }

        void IFerroElement.ElementAttached(ulong root, bool isAttached)
        {
            if (_visualParent != null && (_visualParent != _popupHost || isAttached)) return;
            if (isAttached && Parent == null && FerroElementBridge.ElementOf(FerroImports.PopupOwner(FerroHandle)) is StyledElement belongsTo)
            {
                // A menu or a tip, which is in no tree while it is closed.
                _isInPopup = true;
                using (new AdoptionScope()) SetLogicalParent(belongsTo);
            }
            else if (!isAttached && _isInPopup)
            {
                _isInPopup = false;
                using (new AdoptionScope()) SetLogicalParent(null);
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
            else AttachSubtreeToVisualRoot(owner ?? this, new VisualTreeAttachmentEventArgs(this, owner ?? this));
        }

        /// <summary>Takes the classes FerroUI gave an element it made.</summary>
        internal unsafe void AdoptClasses()
        {
            var handle = FerroHandle;
            foreach (var name in System.Text.Encoding.UTF8.GetString(Media.Imaging.NativeBytes.Of((write, state) => FerroImports.Classes(handle, write, state)).ToArray()).Split('\n', StringSplitOptions.RemoveEmptyEntries))
                if (name[0] != ':') ClassList.Adopt(name, true);
        }

        void IFerroElement.ElementMade(int what) => OnMade(what);
        /// <summary>FerroUI changed the children of a panel it fills itself (0), or the values a template reads of the control (1).</summary>
        internal virtual void OnMade(int what) { }
        void IFerroElement.ElementClassChanged(string name, bool has) => ClassList.Adopt(name, has);
        void IFerroElement.ElementPropertyChanged(int property, in FerroValue value, nint old) => AvaloniaProperty.Reported(property).Adopt(this, in value, old);
        void IFerroElement.ElementInput(ref FerroInputEvent input) => OnElementInput(ref input);
        void IFerroElement.ElementSelectionChanged(ReadOnlySpan<int> ranges, int selectedIndex, int anchor) => ElementSelectionChanged(ranges, selectedIndex, anchor);
        internal virtual void ElementSelectionChanged(ReadOnlySpan<int> ranges, int selectedIndex, int anchor) { }

        /// <summary>The element at the end of a path of handles below this one gets an object FerroUI finds.</summary>
        void IFerroElement.ElementFind(ReadOnlySpan<ulong> path)
        {
            StyledElement current = this;
            foreach (var handle in path)
                if (ChildOf(current, handle) is { } child) current = child;
            if (!ReferenceEquals(current, this)) (current as Visual)?.EnsureElement();
        }

        private static StyledElement? ChildOf(StyledElement parent, ulong handle)
        {
            if (parent is Visual { _visualChildren: { } visuals })
                foreach (var child in visuals)
                    if (child.FerroHandle == handle) return child;
            foreach (var child in ((ILogical)parent).LogicalChildren)
                if (child is StyledElement element && element.FerroHandle == handle) return element;
            return null;
        }

        private protected virtual void OnElementInput(ref FerroInputEvent input) { }
        void IFerroElement.ElementMember(int member) => InvokeElementMember(member);
        bool IFerroElement.ElementCommand(bool execute) => ElementCommand(execute);
        internal virtual bool ElementCommand(bool execute) => false;

        /// <summary>Calls the member FerroUI knows by this number (<c>members</c> in <c>bridge.json</c>), as an override of it expects.</summary>
        internal virtual void InvokeElementMember(int member) { }

        /// <summary>The member of the FerroUI class.</summary>
        private protected void CallElementMember(int member) => FerroElementBridge.CallMember(EnsureElement(), member);

        /// <summary>Has FerroUI call this object for <paramref name="hooks"/>.</summary>
        private protected void RequestHooks(ulong handle, FerroHooks hooks)
        {
            if (handle == 0 || (hooks & ~_hooks) == 0 && _weak.IsAllocated) return;
            _hooks |= hooks;
            if (_weak.IsAllocated)
            {
                FerroElementBridge.Attach(handle, _weak, _hooks);
                return;
            }
            _weak = FerroElementBridge.Attach(handle, this, _hooks);
            SetNativePeer(System.Runtime.InteropServices.GCHandle.ToIntPtr(_weak));
            OnElementKnown(handle);
        }

        private protected virtual void OnElementKnown(ulong handle) { }
        private protected override void OnReportRequested() => EnsureElement();

        /// <summary>FerroUI finds this object, and tells it what it listens to.</summary>
        private protected bool IsElementKnown => _weak.IsAllocated;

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

        void IFerroElement.ElementMeasure(double width, double height, out double measuredWidth, out double measuredHeight)
        {
            var size = MeasureElement(new Size(width, height));
            (measuredWidth, measuredHeight) = (size.Width, size.Height);
        }

        void IFerroElement.ElementArrange(double width, double height, out double arrangedWidth, out double arrangedHeight)
        {
            var size = ArrangeElement(new Size(width, height));
            (arrangedWidth, arrangedHeight) = (size.Width, size.Height);
        }

        void IFerroElement.ElementRender(long drawingContext)
        {
            var context = FerroDrawingContext.Rent(drawingContext);
            try { Render(context); }
            finally { FerroDrawingContext.Return(context); }
        }

        void IFerroElement.ElementBoundsChanged(in FerroRect before, in FerroRect after)
            => RaisePropertyChanged(BoundsProperty, new Rect(before.X, before.Y, before.Width, before.Height), new Rect(after.X, after.Y, after.Width, after.Height));

        void IFerroElement.ElementMeasureInvalidated() => OnElementMeasureInvalidated();
        void IFerroElement.ElementEffectiveViewportChanged(in FerroRect viewport)
            => OnElementEffectiveViewportChanged(new Rect(viewport.X, viewport.Y, viewport.Width, viewport.Height));
        void IFerroElement.ElementLayoutUpdated() => OnElementLayoutUpdated();
        ulong IFerroElement.ElementBuildTemplate(object template, long scope) => BuildElementTemplate(template, scope);
        void IFerroElement.ElementTemplateApplied() => OnElementTemplateApplied();
        void IFerroElement.ElementTemplateRemoved() => OnElementTemplateRemoved();
        bool IFerroElement.ElementClosing(int reason, bool isProgrammatic) => OnElementClosing(reason, isProgrammatic);
        void IFerroElement.ElementClosed() => OnElementClosed();
        string? IFerroElement.ElementItemText(int index) => ElementItemText(index);
        ulong IFerroElement.ElementBuildItem(int index) => ElementBuildItem(index);
        long IFerroElement.ElementScroll(FerroScrollMember member, Span<double> values, IFerroElement? target) => ElementScroll(member, values, target as Visual);
        bool IFerroElement.ElementNeedsContainer(int index, out long recycleKey) => ElementNeedsContainer(index, out recycleKey);
        ulong IFerroElement.ElementCreateContainer(int index, long recycleKey) => ElementCreateContainer(index, recycleKey);
        void IFerroElement.ElementPrepareContainer(IFerroElement? container, int index) => ElementPrepareContainer(container as Visual, index);
        void IFerroElement.ElementContainerPrepared(IFerroElement? container, int index) => ElementContainerPrepared(container as Visual, index);
        void IFerroElement.ElementContainerIndexChanged(IFerroElement? container, int oldIndex, int newIndex) => ElementContainerIndexChanged(container as Visual, oldIndex, newIndex);
        void IFerroElement.ElementClearContainer(IFerroElement? container) => ElementClearContainer(container as Visual);

        private protected virtual Size MeasureElement(Size availableSize) => default;
        private protected virtual Size ArrangeElement(Size finalSize) => finalSize;
        private protected virtual void OnElementMeasureInvalidated() { }
        private protected virtual void OnElementEffectiveViewportChanged(Rect viewport) { }
        private protected virtual void OnElementLayoutUpdated() { }
        internal virtual ulong BuildElementTemplate(object template, long scope) => 0;
        internal virtual void OnElementTemplateApplied() { }
        internal virtual void OnElementTemplateRemoved() { }
        internal virtual bool OnElementClosing(int reason, bool isProgrammatic) => false;
        internal virtual void OnElementClosed() { }
        internal virtual string? ElementItemText(int index) => null;
        internal virtual ulong ElementBuildItem(int index) => 0;
        internal virtual long ElementScroll(FerroScrollMember member, Span<double> values, Visual? target) => 0;
        internal virtual bool ElementNeedsContainer(int index, out long recycleKey) { recycleKey = 0; return true; }
        internal virtual ulong ElementCreateContainer(int index, long recycleKey) => 0;
        internal virtual void ElementPrepareContainer(Visual? container, int index) { }
        internal virtual void ElementContainerPrepared(Visual? container, int index) { }
        internal virtual void ElementContainerIndexChanged(Visual? container, int oldIndex, int newIndex) { }
        internal virtual void ElementClearContainer(Visual? container) { }

        protected internal IAvaloniaList<Visual> VisualChildren => _visualChildren ??= CreateVisualChildren();
        internal bool HasVisualChildren => _visualChildren != null && _visualChildren.Count > 0;
        protected internal Visual? VisualParent => _visualParent;
        protected internal Visual? VisualRoot => _visualRoot;
        public bool IsEffectivelyVisible => IsVisible && (_visualParent == null || _visualParent.IsEffectivelyVisible);

        private AvaloniaList<Visual> CreateVisualChildren()
        {
            var list = new AvaloniaList<Visual>(2) { ResetBehavior = ResetBehavior.Remove };
            list.CollectionChanged += OnVisualChildrenChanged;
            return list;
        }

        private void OnVisualChildrenChanged(object? sender, System.Collections.Specialized.NotifyCollectionChangedEventArgs e)
        {
            if (!IsAdopting) SyncVisualChildren(e);
            if (e.OldItems != null)
            {
                foreach (var item in e.OldItems)
                {
                    if (item is Visual child)
                    {
                        if (ReferenceEquals(child._visualParent, this))
                        {
                            if (child._visualRoot != null)
                                child.DetachSubtreeFromVisualRoot(new VisualTreeAttachmentEventArgs(this, child._visualRoot));
                            child._visualParent = null;
                            child.OnVisualParentChanged(this, null!);
                        }
                    }
                }
            }
            if (e.NewItems != null)
            {
                foreach (var item in e.NewItems)
                {
                    if (item is Visual child)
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
                        if (child.TemplatedParent != null)
                            child.EnsureStylingUpToDate();
                    }
                }
            }
        }

        public event EventHandler<VisualTreeAttachmentEventArgs>? AttachedToVisualTree;
        public event EventHandler<VisualTreeAttachmentEventArgs>? DetachedFromVisualTree;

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
            foreach (var item in e.NewItems)
            {
                if (item is Visual { FerroHandle: not 0 } child) FerroElementBridge.InsertVisualChild(parent, child.FerroHandle, index);
                if (index >= 0) index++;
            }
        }

        public Rect Bounds
        {
            get
            {
                var h = FerroHandle;
                if (h == 0 || !FerroNative.IsAvailable) return default;
                var b = FerroElementBridge.LayoutInfo(h).Bounds;
                return new Rect(b.X, b.Y, b.Width, b.Height);
            }
            // The layout places an element: what an override of ArrangeCore sets is not kept.
            protected set { }
        }

        public virtual void Render(DrawingContext context) { }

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

        private List<DrawnValue>? _drawnWith;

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
        private sealed class DrawnValue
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
            if (h != 0 && FerroNative.IsAvailable) FerroNative.InvalidateVisual(h);
        }

        protected virtual void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e) { }
        protected virtual void OnAttachedToVisualTreeCore(VisualTreeAttachmentEventArgs e)
        {
            OnAttachedToVisualTree(e);
            AttachedToVisualTree?.Invoke(this, e);
        }

        protected virtual void OnDetachedFromVisualTree(VisualTreeAttachmentEventArgs e) { }
        protected virtual void OnDetachedFromVisualTreeCore(VisualTreeAttachmentEventArgs e)
        {
            OnDetachedFromVisualTree(e);
            DetachedFromVisualTree?.Invoke(this, e);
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

        internal virtual void NotifyVisualTreeAttached() { }
        internal virtual void NotifyVisualTreeDetached() { }

        private void AttachSubtreeToVisualRoot(Visual root, VisualTreeAttachmentEventArgs args)
        {
            if (ReferenceEquals(_visualRoot, root)) return;
            _visualRoot = root;
            SetLeftTree(false);
            EnsureStylingUpToDate();
            InitializeIfNeeded();
            OnAttachedToVisualTreeCore(args);
            NotifyVisualTreeAttached();
            if (_visualChildren != null)
            {
                for (int i = 0; i < _visualChildren.Count; i++)
                    _visualChildren[i].AttachSubtreeToVisualRoot(root, args);
            }
        }

        private void DetachSubtreeFromVisualRoot(VisualTreeAttachmentEventArgs args)
        {
            if (_visualRoot == null) return;
            if (_visualChildren != null)
            {
                for (int i = 0; i < _visualChildren.Count; i++)
                    _visualChildren[i].DetachSubtreeFromVisualRoot(args);
            }
            _visualRoot = null;
            SetLeftTree(true);
            NotifyVisualTreeDetached();
            OnDetachedFromVisualTreeCore(args);
        }

        /// <summary>Keeps the .NET trees after FerroUI took the child (<see cref="StyledElement.AdoptionScope"/>).</summary>
        internal void AttachVisualChild(Visual child)
        {
            using var adoption = new AdoptionScope();
            var list = VisualChildren;
            if (!ReferenceEquals(child._visualParent, this))
                list.Add(child);
            if (!ReferenceEquals(child.Parent, this) && child.Parent == null)
                child.SetLogicalParent(this);
        }

        internal void DetachVisualChild(Visual child, int at = -1)
        {
            using var adoption = new AdoptionScope();
            if (_visualChildren != null) RemoveFrom(_visualChildren, child, at);
            if (ReferenceEquals(child.Parent, this))
                child.SetLogicalParent(null);
        }

        private bool _hasMirrorTransform;

        public bool HasMirrorTransform
        {
            get => _hasMirrorTransform;
            protected set => SetAndRaise(HasMirrorTransformProperty, ref _hasMirrorTransform, value);
        }

        public static FlowDirection GetFlowDirection(Visual visual)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            return visual.FlowDirection;
        }

        public static void SetFlowDirection(Visual visual, FlowDirection value)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            visual.FlowDirection = value;
        }

        protected internal virtual void InvalidateMirrorTransform()
        {
            ulong fdBit = FlowDirectionProperty.InheritedBit;
            if (!_hasMirrorTransform && fdBit != 0
                && (_effectiveInheritedMask & fdBit) == 0
                && (_visualParent == null || (_visualParent._effectiveInheritedMask & fdBit) == 0))
            {
                return;
            }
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
                if (_visualChildren != null)
                {
                    for (int i = 0; i < _visualChildren.Count; i++)
                        _visualChildren[i].InvalidateMirrorTransform();
                }
            }
        }

        internal Matrix GetVisualTransformOnlyMatrix()
        {
            var rt = RenderTransform;
            if (rt == null) return Matrix.Identity;
            var value = rt.Value;
            if (value.IsIdentity) return Matrix.Identity;
            var origin = RenderTransformOrigin.ToPixels(Bounds.Size);
            if (origin == default) return value;
            return Matrix.CreateTranslation(-origin) * value * Matrix.CreateTranslation(origin);
        }

        internal Matrix GetVisualMatrixToParent()
        {
            var b = Bounds;
            var m = GetVisualTransformOnlyMatrix();
            if (b.X != 0 || b.Y != 0)
                m = m * Matrix.CreateTranslation(b.X, b.Y);
            return m;
        }
    }
}

namespace Avalonia.Interactivity
{
    internal sealed class SimpleSubject<T> : IObservable<T>
    {
        private readonly List<IObserver<T>> _observers = new();
        public bool HasObservers => _observers.Count > 0;
        public IDisposable Subscribe(IObserver<T> observer)
        {
            if (observer is null) throw new ArgumentNullException(nameof(observer));
            lock (_observers) _observers.Add(observer);
            return new Sub(this, observer);
        }
        public void OnNext(T value)
        {
            IObserver<T>[] snapshot;
            lock (_observers)
            {
                if (_observers.Count == 0) return;
                snapshot = _observers.ToArray();
            }
            for (int i = 0; i < snapshot.Length; i++)
                snapshot[i].OnNext(value);
        }
        private sealed class Sub(SimpleSubject<T> owner, IObserver<T> obs) : IDisposable
        {
            public void Dispose() { lock (owner._observers) owner._observers.Remove(obs); }
        }
    }

    public partial class RoutedEventRegistry
    {
        private readonly Dictionary<Type, List<RoutedEvent>> _registered = new();
        private readonly List<RoutedEvent> _all = new();

        public static RoutedEventRegistry Instance { get; } = new();
        public RoutedEventRegistry() { }

        public void Register(Type type, RoutedEvent @event)
        {
            if (type is null || @event is null) return;
            lock (_registered)
            {
                if (!_registered.TryGetValue(type, out var list))
                {
                    list = new List<RoutedEvent>();
                    _registered[type] = list;
                }
                if (!list.Contains(@event)) list.Add(@event);
                if (!_all.Contains(@event)) _all.Add(@event);
            }
        }

        public IEnumerable<RoutedEvent> GetAllRegistered()
        {
            lock (_registered) return _all.ToArray();
        }

        public IReadOnlyList<RoutedEvent> GetRegistered(Type type)
        {
            lock (_registered)
            {
                if (_registered.TryGetValue(type, out var list))
                    return list.ToArray();
            }
            return Array.Empty<RoutedEvent>();
        }

        public IReadOnlyList<RoutedEvent> GetRegistered<TOwner>() => GetRegistered(typeof(TOwner));
    }

    public partial class RoutedEvent
    {
        internal readonly record struct ClassHandlerEntry(Type TargetType, Delegate Handler, RoutingStrategies Routes, bool HandledToo, Action<Delegate, object, RoutedEventArgs>? Adapter, bool IsOwn = false);

        private readonly string _name;
        private readonly RoutingStrategies _routingStrategies;
        private readonly Type _eventArgsType;
        private readonly Type _ownerType;
        private readonly SimpleSubject<ValueTuple<object, RoutedEventArgs>> _raised = new();
        private readonly SimpleSubject<RoutedEventArgs> _routeFinished = new();
        /// <summary>The handlers of classes: another array for each change, so that a raise reads it as it is.</summary>
        internal volatile ClassHandlerEntry[] _classHandlers = [];
        private bool _hasHandlers;

        /// <summary>Whether raising the event reaches anybody.</summary>
        internal bool IsHeard => _hasHandlers || _classHandlers.Length > 0 || _raised.HasObservers || _routeFinished.HasObservers;

        internal void AddsHandler() => _hasHandlers = true;
        internal long FerroEventId { get; }

        public RoutedEvent(string name, RoutingStrategies routingStrategies, Type eventArgsType, Type ownerType)
        {
            _name = name;
            _routingStrategies = name is "Loaded" or "Unloaded" ? RoutingStrategies.Direct : routingStrategies;
            _eventArgsType = eventArgsType;
            _ownerType = ownerType;
            if (FerroIds.EventIdByName.TryGetValue(name, out var eid))
                FerroEventId = eid;
            RoutedEventRegistry.Instance.Register(ownerType, this);
        }

        public string Name => _name;
        public RoutingStrategies RoutingStrategies => _routingStrategies;
        public Type EventArgsType => _eventArgsType;
        public Type OwnerType => _ownerType;
        public bool HasRaisedSubscriptions => _raised.HasObservers;

        public IObservable<ValueTuple<object, RoutedEventArgs>> Raised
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

        internal void InvokeRaised(object sender, RoutedEventArgs e) => _raised.OnNext((sender, e));

        /// <summary>The handlers of the classes of <paramref name="target"/>, before its own.</summary>
        internal void InvokeClassHandlers(Interactive target, RoutedEventArgs e, RoutingStrategies phase, bool withOwn = true)
        {
            foreach (var handler in _classHandlers)
            {
                if ((handler.Routes & phase) == 0 || handler.IsOwn && !withOwn || e.Handled && !handler.HandledToo || !handler.TargetType.IsInstanceOfType(target)) continue;
                if (handler.Adapter != null) handler.Adapter(handler.Handler, target, e);
                else InvokeHandler(handler.Handler, target, e);
            }
            if (HasRaisedSubscriptions) InvokeRaised(target, e);
        }
        internal void InvokeRouteFinished(RoutedEventArgs e) => _routeFinished.OnNext(e);

        public IDisposable AddClassHandler(
            Type targetType,
            EventHandler<RoutedEventArgs> handler,
            RoutingStrategies routes = RoutingStrategies.Direct | RoutingStrategies.Bubble,
            bool handledEventsToo = false)
        {
            return AddClassHandlerInternal(new ClassHandlerEntry(targetType, handler, routes, handledEventsToo, null));
        }

        internal IDisposable AddClassHandlerInternal(ClassHandlerEntry entry)
        {
            lock (_raised) _classHandlers = [.. _classHandlers, entry];
            if (!entry.IsOwn) Listen(inClass: true);
            return new ClassHandlerDisp(this, entry);
        }

        private sealed class ClassHandlerDisp(RoutedEvent owner, ClassHandlerEntry entry) : IDisposable
        {
            public void Dispose()
            {
                lock (owner._raised)
                    if (Array.IndexOf(owner._classHandlers, entry) is >= 0 and var at) owner._classHandlers = [.. owner._classHandlers[..at], .. owner._classHandlers[(at + 1)..]];
            }
        }

        public override string ToString() => $"{_ownerType.Name}.{_name}";

        public static RoutedEvent<TEventArgs> Register<TOwner, TEventArgs>(string name, RoutingStrategies routingStrategy)
            where TEventArgs : RoutedEventArgs
            => new(name, routingStrategy, typeof(TOwner));

        public static RoutedEvent<TEventArgs> Register<TEventArgs>(string name, RoutingStrategies routingStrategy, Type ownerType)
            where TEventArgs : RoutedEventArgs
            => new(name, routingStrategy, ownerType);
    }

    public partial class RoutedEvent<TEventArgs>
    {
        public RoutedEvent(string name, RoutingStrategies routingStrategies, Type ownerType)
            : base(name, routingStrategies, typeof(TEventArgs), ownerType) { }

        public IDisposable AddClassHandler<TTarget>(
            Action<TTarget, TEventArgs> handler,
            RoutingStrategies routes = RoutingStrategies.Direct | RoutingStrategies.Bubble,
            bool handledEventsToo = false) where TTarget : Interactive
        {
            var entry = new ClassHandlerEntry(
                typeof(TTarget),
                handler,
                routes,
                handledEventsToo,
                static (del, sender, args) =>
                {
                    if (sender is TTarget t && args is TEventArgs typed)
                        ((Action<TTarget, TEventArgs>)del)(t, typed);
                });
            return AddClassHandlerInternal(entry);
        }
    }

    public partial class RoutedEventArgs
    {
        public RoutedEventArgs() { }
        public RoutedEventArgs(RoutedEvent? routedEvent) { RoutedEvent = routedEvent; }
        public RoutedEventArgs(RoutedEvent? routedEvent, object? source) { RoutedEvent = routedEvent; Source = source; }
        public bool Handled { get; set; }
        public RoutingStrategies Route { get; set; }
        public RoutedEvent? RoutedEvent { get; set; }
        public object? Source { get; set; }
    }

    public partial class EventRoute
    {
        private readonly record struct RouteItem(Interactive Target, Delegate? Handler, RoutingStrategies Routes, bool HandledToo, Action<Delegate, object, RoutedEventArgs>? Adapter);
        private readonly RoutedEvent _event = null!;
        private readonly List<RouteItem> _route = new();

        public EventRoute(RoutedEvent e) { _event = e ?? throw new ArgumentNullException(nameof(e)); }
        protected internal EventRoute() { }

        public bool HasHandlers => _route.Count > 0;

        public void Add(
            Interactive target,
            Delegate handler,
            RoutingStrategies routes,
            bool handledEventsToo = false,
            Action<Delegate, object, RoutedEventArgs>? adapter = null)
        {
            _route.Add(new RouteItem(target, handler, routes, handledEventsToo, adapter));
        }

        public void AddClassHandler(Interactive target)
        {
            _route.Add(new RouteItem(target, null, RoutingStrategies.Direct | RoutingStrategies.Tunnel | RoutingStrategies.Bubble, true, null));
        }

        public void RaiseEvent(Interactive source, RoutedEventArgs e)
        {
            if (e is null) throw new ArgumentNullException(nameof(e));
            e.Source ??= source;
            e.RoutedEvent ??= _event;
            var strategies = _event.RoutingStrategies;

            if ((strategies & RoutingStrategies.Direct) != 0 && (strategies & (RoutingStrategies.Tunnel | RoutingStrategies.Bubble)) == 0)
            {
                e.Route = RoutingStrategies.Direct;
                InvokeTargets(e);
            }
            else
            {
                if ((strategies & RoutingStrategies.Tunnel) != 0)
                {
                    e.Route = RoutingStrategies.Tunnel;
                    InvokeTargets(e);
                }
                if ((strategies & RoutingStrategies.Bubble) != 0)
                {
                    e.Route = RoutingStrategies.Bubble;
                    InvokeTargets(e);
                }
                else if ((strategies & RoutingStrategies.Direct) != 0)
                {
                    e.Route = RoutingStrategies.Direct;
                    InvokeTargets(e);
                }
            }

            _event.InvokeRouteFinished(e);
        }

        private void InvokeTargets(RoutedEventArgs e)
        {
            bool isTunnel = e.Route == RoutingStrategies.Tunnel;
            Interactive? target = null;
            for (int n = 0; n < _route.Count; n++)
            {
                var item = _route[isTunnel ? _route.Count - 1 - n : n];
                if (!ReferenceEquals(item.Target, target))
                {
                    if (target is not null && e.Route == RoutingStrategies.Direct) return;
                    _event.InvokeClassHandlers(target = item.Target, e, e.Route);
                }
                if (item.Handler is null || (item.Routes & e.Route) == 0 || e.Handled && !item.HandledToo) continue;
                if (item.Adapter != null) item.Adapter(item.Handler, target, e);
                else _event.InvokeHandler(item.Handler, target, e);
            }
        }

        public void Dispose() => _route.Clear();
    }

    public partial class Interactive
    {
        private Dictionary<RoutedEvent, List<(Delegate Handler, RoutingStrategies Routes, bool HandledToo)>>? _handlers;

        /// <summary>An event FerroUI only tells about when asked.</summary>
        private protected virtual void OnHandlerAdded(RoutedEvent routedEvent) { }

        public void AddHandler(RoutedEvent routedEvent, Delegate handler, RoutingStrategies routes = RoutingStrategies.Direct | RoutingStrategies.Bubble, bool handledEventsToo = false)
        {
            if (routedEvent is null || handler is null) return;
            _handlers ??= new Dictionary<RoutedEvent, List<(Delegate, RoutingStrategies, bool)>>(2);
            if (!_handlers.TryGetValue(routedEvent, out var list))
            {
                list = new List<(Delegate, RoutingStrategies, bool)>(2);
                _handlers[routedEvent] = list;
            }
            list.Add((handler, routes, handledEventsToo));
            routedEvent.AddsHandler();
            OnHandlerAdded(routedEvent);
            if (list.Count > 1) return;
            routedEvent.Listen(inClass: false);
            if (routedEvent.InputKind >= 0) UpdateInputInterest();
        }

        public void AddHandler<TEventArgs>(RoutedEvent<TEventArgs> routedEvent, EventHandler<TEventArgs> handler, RoutingStrategies routes = RoutingStrategies.Direct | RoutingStrategies.Bubble, bool handledEventsToo = false)
            where TEventArgs : RoutedEventArgs
            => AddHandler((RoutedEvent)routedEvent, (Delegate)handler, routes, handledEventsToo);

        public void RemoveHandler(RoutedEvent routedEvent, Delegate handler)
        {
            if (routedEvent is null || handler is null || _handlers == null) return;
            if (_handlers.TryGetValue(routedEvent, out var list))
            {
                if (list.RemoveAll(x => Equals(x.Handler, handler)) > 0 && list.Count == 0 && routedEvent.InputKind >= 0) UpdateInputInterest();
            }
        }

        public void RemoveHandler<TEventArgs>(RoutedEvent<TEventArgs> routedEvent, EventHandler<TEventArgs> handler)
            where TEventArgs : RoutedEventArgs
            => RemoveHandler((RoutedEvent)routedEvent, (Delegate)handler);

        protected EventRoute BuildEventRoute(RoutedEvent e)
        {
            if (e is null) throw new ArgumentNullException(nameof(e));
            var route = new EventRoute(e);
            bool walkUp = (e.RoutingStrategies & (RoutingStrategies.Bubble | RoutingStrategies.Tunnel)) != 0;

            Interactive? cur = this;
            while (cur != null)
            {
                route.AddClassHandler(cur);
                if (cur._handlers != null && cur._handlers.TryGetValue(e, out var list))
                {
                    foreach (var entry in list.ToArray())
                        route.Add(cur, entry.Handler, entry.Routes, entry.HandledToo);
                }
                if (!walkUp) break;
                cur = cur.GetInteractiveParent();
            }
            return route;
        }

        public void RaiseEvent(RoutedEventArgs e)
        {
            if (e?.RoutedEvent is null) return;
            e.Source ??= this;
            if (e.RoutedEvent.InputKind >= 0 && RaiseInput(e)) return;
            if (!e.RoutedEvent.IsHeard) return;
            if (e.RoutedEvent.RoutingStrategies == RoutingStrategies.Direct && (_handlers is null || !_handlers.ContainsKey(e.RoutedEvent)))
            {
                e.Route = RoutingStrategies.Direct;
                e.RoutedEvent.InvokeClassHandlers(this, e, RoutingStrategies.Direct);
                e.RoutedEvent.InvokeRouteFinished(e);
                return;
            }
            using var route = BuildEventRoute(e.RoutedEvent);
            route.RaiseEvent(this, e);
        }
    }

    public static partial class InteractiveExtensions
    {
        public static Interactive? GetInteractiveParent(this Interactive o)
        {
            if (o is null) throw new ArgumentNullException(nameof(o));
            for (Visual? cur = o.VisualParent; cur != null; cur = cur.VisualParent)
                if (cur is Interactive i) return i;
            for (StyledElement? cur = o.Parent; cur != null; cur = cur.Parent)
                if (cur is Interactive i) return i;
            return null;
        }

        public static IDisposable AddDisposableHandler<TEventArgs>(
            this Interactive o,
            RoutedEvent<TEventArgs> routedEvent,
            EventHandler<TEventArgs> handler,
            RoutingStrategies routes = RoutingStrategies.Direct | RoutingStrategies.Bubble,
            bool handledEventsToo = false) where TEventArgs : RoutedEventArgs
        {
            o.AddHandler(routedEvent, handler, routes, handledEventsToo);
            return new HandlerDisp(o, routedEvent, handler);
        }

        public static IObservable<TEventArgs> GetObservable<TEventArgs>(
            this Interactive o,
            RoutedEvent<TEventArgs> routedEvent,
            RoutingStrategies routes = RoutingStrategies.Direct | RoutingStrategies.Bubble,
            bool handledEventsToo = false) where TEventArgs : RoutedEventArgs
            => new EventObs<TEventArgs>(o, routedEvent, routes, handledEventsToo);

        private sealed class HandlerDisp(Interactive target, RoutedEvent ev, Delegate handler) : IDisposable
        {
            public void Dispose() => target.RemoveHandler(ev, handler);
        }

        private sealed class EventObs<TEventArgs>(Interactive target, RoutedEvent<TEventArgs> ev, RoutingStrategies routes, bool handledToo)
            : IObservable<TEventArgs> where TEventArgs : RoutedEventArgs
        {
            public IDisposable Subscribe(IObserver<TEventArgs> observer)
            {
                EventHandler<TEventArgs> h = (_, e) => observer.OnNext(e);
                return target.AddDisposableHandler(ev, h, routes, handledToo);
            }
        }
    }
}

namespace Avalonia.Styling
{
    public sealed partial class ThemeVariant
    {
        private readonly object _key;
        private readonly ThemeVariant? _inheritVariant;

        public static ThemeVariant Default { get; } = new("Default", null);
        public static ThemeVariant Light { get; } = new("Light", Default);
        public static ThemeVariant Dark { get; } = new("Dark", Default);

        public ThemeVariant(object key, ThemeVariant? inheritVariant)
        {
            _key = key;
            _inheritVariant = inheritVariant;
        }

        public object Key => _key;
        public ThemeVariant? InheritVariant => _inheritVariant;
        public bool Equals(ThemeVariant? other) => other is not null && Equals(_key, other._key);
        public override bool Equals(object? obj) => obj is ThemeVariant tv && Equals(tv);
        public override int GetHashCode() => _key?.GetHashCode() ?? 0;
        public override string ToString() => _key?.ToString() ?? "Default";
        public static bool operator ==(ThemeVariant? left, ThemeVariant? right) => Equals(left, right);
        public static bool operator !=(ThemeVariant? left, ThemeVariant? right) => !Equals(left, right);
    }
}

namespace Avalonia.Controls
{
    public partial class NameScope
    {
        private readonly Dictionary<string, object> _names = new(StringComparer.Ordinal);
        private bool _isCompleted;
        /// <summary>The names a scope has of its own.</summary>
        internal static IReadOnlyDictionary<string, object> NamesOf(INameScope? scope) => scope switch
        {
            NameScope own => own._names,
            ChildNameScope child => child.Own._names,
            _ => System.Collections.Immutable.ImmutableDictionary<string, object>.Empty,
        };
        public bool IsCompleted => _isCompleted;
        public void Complete()
        {
            _isCompleted = true;
            if (_awaited is not { } awaited) return;
            _awaited = null;
            foreach (var source in awaited.Values) source.SetResult(null);
        }

        private Dictionary<string, SynchronousCompletionAsyncResultSource<object?>>? _awaited;

        public void Register(string name, object element)
        {
            if (_isCompleted) throw new InvalidOperationException("NameScope is completed, no further registrations are allowed");
            ArgumentNullException.ThrowIfNull(name);
            ArgumentNullException.ThrowIfNull(element);
            if (_names.TryGetValue(name, out var known))
            {
                if (known != element) throw new ArgumentException($"Control with the name '{name}' already registered.");
                return;
            }
            _names.Add(name, element);
            if (_awaited?.Remove(name, out var awaited) == true) awaited.SetResult(element);
        }

        public object? Find(string name) => _names.TryGetValue(name, out var o) ? o : null;

        /// <summary>The element of a name, which may be registered later: until the scope is completed.</summary>
        public SynchronousCompletionAsyncResult<object?> FindAsync(string name)
        {
            if (Find(name) is { } known) return new(known);
            if (_isCompleted) return new((object?)null);
            _awaited ??= new(StringComparer.Ordinal);
            if (!_awaited.TryGetValue(name, out var source)) _awaited[name] = source = new();
            return source.AsyncResult;
        }
        public static INameScope? GetNameScope(StyledElement styled) => styled.GetValue(NameScopeProperty);
        public static void SetNameScope(StyledElement styled, INameScope? value) => styled.SetValue(NameScopeProperty, value!);
    }

    /// <summary>The names of content that is built later, which also sees the names around it.</summary>
    internal sealed class ChildNameScope(INameScope parent) : INameScope
    {
        private readonly NameScope _own = new();
        internal NameScope Own => _own;

        public bool IsCompleted => _own.IsCompleted;
        public void Register(string name, object element) => _own.Register(name, element);
        public void Complete() => _own.Complete();
        public object? Find(string name) => _own.Find(name) ?? (_own.IsCompleted ? parent.Find(name) : null);

        public SynchronousCompletionAsyncResult<object?> FindAsync(string name)
        {
            var result = new SynchronousCompletionAsyncResultSource<object?>();
            var own = _own.FindAsync(name);
            own.OnCompleted(() =>
            {
                if (own.GetResult() is { } found) { result.SetResult(found); return; }
                var around = parent.FindAsync(name);
                around.OnCompleted(() => result.SetResult(around.GetResult()));
            });
            return result.AsyncResult;
        }
    }

    public static partial class NameScopeExtensions
    {
        public static INameScope? FindNameScope(this ILogical control)
            => control is StyledElement se ? se.FindNameScope() : null;

        public static T? Find<T>(this INameScope nameScope, string name) where T : class
            => nameScope?.Find(name) as T;

        public static T? Find<T>(this ILogical anchor, string name) where T : class
            => anchor.FindNameScope()?.Find(name) as T;

        public static T Get<T>(this INameScope nameScope, string name) where T : class
            => nameScope.Find<T>(name) ?? throw new KeyNotFoundException($"Could not find control '{name}'.");

        public static T Get<T>(this ILogical anchor, string name) where T : class
            => anchor.Find<T>(name) ?? throw new KeyNotFoundException($"Could not find control '{name}'.");
    }

    public static partial class ResourceNodeExtensions
    {
        public static bool TryGetResource(this IResourceHost control, object key, out object? value)
            => control.TryGetResource(key, (control as IThemeVariantHost)?.ActualThemeVariant, out value);
        public static bool TryFindResource(this IResourceHost control, object key, out object? value)
            => control.TryFindResource(key, null, out value);
        public static bool TryFindResource(this IResourceHost control, object key, ThemeVariant? theme, out object? value)
        {
            if (control is StyledElement se) return se.TryFindResource(key, theme, out value);
            return control.TryGetResource(key, theme, out value);
        }
        public static object? FindResource(this IResourceHost control, object key)
            => control.TryFindResource(key, null, out var v) ? v : null;
        public static object? FindResource(this IResourceHost control, ThemeVariant? theme, object key)
            => control.TryFindResource(key, theme, out var v) ? v : null;

        public static IObservable<object?> GetResourceObservable(this IResourceHost control, object key, Func<object?, object?>? converter = null)
            => new ResourceHostObservable(control, key, converter);

        public static IObservable<object?> GetResourceObservable(this IResourceProvider resourceProvider, object key, Func<object?, object?>? converter = null)
            => new ResourceProviderObservable(resourceProvider, key, null, converter);

        public static IObservable<object?> GetResourceObservable(this IResourceProvider resourceProvider, object key, ThemeVariant? defaultThemeVariant, Func<object?, object?>? converter = null)
            => new ResourceProviderObservable(resourceProvider, key, defaultThemeVariant, converter);

        private sealed class ResourceHostObservable(IResourceHost host, object key, Func<object?, object?>? converter) : IObservable<object?>
        {
            public IDisposable Subscribe(IObserver<object?> observer)
            {
                if (observer is null) throw new ArgumentNullException(nameof(observer));
                var sub = new Subscription(host, key, converter, observer);
                sub.Publish();
                return sub;
            }

            private sealed class Subscription : IDisposable
            {
                private readonly IResourceHost _host;
                private readonly object _key;
                private readonly Func<object?, object?>? _converter;
                private readonly IObserver<object?> _observer;
                private StyledElement? _templatedParent;
                private bool _disposed;

                public Subscription(IResourceHost host, object key, Func<object?, object?>? converter, IObserver<object?> observer)
                {
                    _host = host;
                    _key = key;
                    _converter = converter;
                    _observer = observer;
                    _host.ResourcesChanged += OnChanged;
                    if (_host is StyledElement se)
                    {
                        se.ActualThemeVariantChanged += OnThemeChanged;
                        se.AttachedToLogicalTree += OnTreeChanged;
                        se.PropertyChanged += OnPropertyChanged;
                        HookTemplatedParent(se.TemplatedParent as StyledElement);
                    }
                    if (_host is Visual vis)
                        vis.AttachedToVisualTree += OnVisualAttached;
                }

                private void HookTemplatedParent(StyledElement? tp)
                {
                    if (ReferenceEquals(_templatedParent, tp)) return;
                    if (_templatedParent != null)
                        _templatedParent.ResourcesChanged -= OnChanged;
                    _templatedParent = tp;
                    if (_templatedParent != null)
                        _templatedParent.ResourcesChanged += OnChanged;
                }

                private void OnChanged(object? sender, ResourcesChangedEventArgs e) => Publish();
                private void OnThemeChanged(object? sender, EventArgs e) => Publish();
                private void OnTreeChanged(object? sender, LogicalTreeAttachmentEventArgs e) => Publish();
                private void OnVisualAttached(object? sender, VisualTreeAttachmentEventArgs e)
                {
                    if (_host is StyledElement se)
                        HookTemplatedParent(se.TemplatedParent as StyledElement);
                    Publish();
                }
                private void OnPropertyChanged(object? sender, AvaloniaPropertyChangedEventArgs e)
                {
                    if (e.Property == StyledElement.TemplatedParentProperty)
                    {
                        HookTemplatedParent(e.NewValue as StyledElement);
                        Publish();
                    }
                }

                public void Publish()
                {
                    if (_disposed) return;
                    bool found = _host.TryFindResource(_key, (_host as IThemeVariantHost)?.ActualThemeVariant, out var val);
                    if (!found && _host is StyledElement se && se.TemplatedParent is StyledElement tp)
                        found = tp.TryFindResource(_key, se.ActualThemeVariant, out val);
                    object? resolved = found ? val : AvaloniaProperty.UnsetValue;
                    if (_converter != null && !ReferenceEquals(resolved, AvaloniaProperty.UnsetValue))
                        resolved = _converter(resolved);
                    _observer.OnNext(resolved);
                }

                public void Dispose()
                {
                    if (_disposed) return;
                    _disposed = true;
                    _host.ResourcesChanged -= OnChanged;
                    HookTemplatedParent(null);
                    if (_host is StyledElement se)
                    {
                        se.ActualThemeVariantChanged -= OnThemeChanged;
                        se.AttachedToLogicalTree -= OnTreeChanged;
                        se.PropertyChanged -= OnPropertyChanged;
                    }
                    if (_host is Visual vis)
                        vis.AttachedToVisualTree -= OnVisualAttached;
                }
            }
        }

        private sealed class ResourceProviderObservable(IResourceProvider provider, object key, ThemeVariant? theme, Func<object?, object?>? converter) : IObservable<object?>
        {
            public IDisposable Subscribe(IObserver<object?> observer)
            {
                if (observer is null) throw new ArgumentNullException(nameof(observer));
                void Emit()
                {
                    bool found = provider.TryGetResource(key, theme, out var val);
                    object? resolved = found ? val : AvaloniaProperty.UnsetValue;
                    if (converter != null && !ReferenceEquals(resolved, AvaloniaProperty.UnsetValue))
                        resolved = converter(resolved);
                    observer.OnNext(resolved);
                }
                EventHandler onOwnerChanged = (_, _) => Emit();
                provider.OwnerChanged += onOwnerChanged;
                Emit();
                return new ActionDisposable(() => provider.OwnerChanged -= onOwnerChanged);
            }

            private sealed class ActionDisposable(Action dispose) : IDisposable
            {
                private Action? _dispose = dispose;
                public void Dispose() => System.Threading.Interlocked.Exchange(ref _dispose, null)?.Invoke();
            }
        }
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
        public void FillRectangle(IBrush brush, Rect rect, float cornerRadius = 0)
            => DrawRectangle(brush, null, rect, cornerRadius, cornerRadius);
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
        public void DrawRectangle(IPen pen, Rect rect, float cornerRadius = 0f) => DrawRectangle(null, pen, rect, cornerRadius, cornerRadius);
        public virtual void DrawImage(IImage source, Rect rect) => DrawImage(source, new Rect(source.Size), rect);
        public virtual void DrawImage(IImage source, Rect sourceRect, Rect destRect) { if (destRect.Width > 0 && destRect.Height > 0) source.Draw(this, sourceRect, destRect); }
        /// <summary>Draws an image that FerroUI has.</summary>
        internal virtual void DrawNativeImage(ulong image, Rect source, Rect destination) { }

        /// <summary>Draws a text of FerroUI, and says how many runs in it an application draws itself.</summary>
        internal virtual unsafe int DrawNativeText(long text, Point origin, FerroPaint* foreground) => 0;

        public virtual void DrawText(FormattedText text, Point origin)
        {
            ArgumentNullException.ThrowIfNull(text);
            text.Draw(this, origin);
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

    /// <summary>
    /// Concrete FerroUI DrawingContext that forwards Avalonia custom Render(DrawingContext) calls
    /// straight into FerroUI's shared-memory ring / native Draw* C ABI.
    /// </summary>
    public sealed unsafe class FerroDrawingContext : DrawingContext
    {
        [ThreadStatic]
        private static FerroDrawingContext? s_tlsInstance;

        private long _ctx;

        public FerroDrawingContext(long nativeCtx) { _ctx = nativeCtx; }

        /// <summary>Reuses a thread-local DrawingContext wrapper to avoid per-Render allocations.</summary>
        internal static FerroDrawingContext Rent(long nativeCtx)
        {
            var inst = s_tlsInstance;
            if (inst != null)
            {
                s_tlsInstance = null;
                inst._ctx = nativeCtx;
                return inst;
            }
            return new FerroDrawingContext(nativeCtx);
        }

        internal static void Return(FerroDrawingContext ctx)
        {
            // Flush any ring-batched DrawRect ops before the native DrawingContext frame pops!
            FerroSharedRing.TryGetExisting()?.Flush();
            ctx._ctx = 0;
            s_tlsInstance ??= ctx;
        }

        [System.Runtime.CompilerServices.MethodImpl(System.Runtime.CompilerServices.MethodImplOptions.AggressiveInlining)]
        private static void FlushRingIfPending()
        {
            var ring = FerroSharedRing.TryGetExisting();
            if (ring != null && ring.HasPending)
                ring.Flush();
        }

        private readonly bool _isOwn;

        /// <summary>A drawing that its caller ends, into a bitmap or a group.</summary>
        internal FerroDrawingContext(long nativeCtx, bool isOwn) => (_ctx, _isOwn) = (nativeCtx, isOwn);

        /// <summary>The rectangle and the radii of its corners from the top left clockwise.</summary>
        private static void Write(double* place, in RoundedRect shape)
        {
            var rect = shape.Rect;
            (place[0], place[1], place[2], place[3]) = (rect.X, rect.Y, rect.Width, rect.Height);
            (place[4], place[5], place[6], place[7]) = (shape.RadiiTopLeft.X, shape.RadiiTopLeft.Y, shape.RadiiTopRight.X, shape.RadiiTopRight.Y);
            (place[8], place[9], place[10], place[11]) = (shape.RadiiBottomRight.X, shape.RadiiBottomRight.Y, shape.RadiiBottomLeft.X, shape.RadiiBottomLeft.Y);
        }

        protected override void DrawRectangleCore(IBrush? brush, IPen? pen, RoundedRect rrect, BoxShadows boxShadows = default)
        {
            if (!FerroNative.IsAvailable) return;
            var (fill, stroke) = (NativeMedia.Paint(brush), NativeMedia.Stroke(pen));
            var ring = FerroSharedRing.TryGetExisting();
            if (ring is { IsBatching: true } && fill.Object == 0 && stroke.Object == 0 && boxShadows.Count == 0 && !rrect.IsRounded)
            {
                ring.EnqueueDrawRect(_ctx, rrect.Rect.X, rrect.Rect.Y, rrect.Rect.Width, rrect.Rect.Height, fill.Argb, stroke.Paint.Argb, stroke.Thickness);
                return;
            }
            FlushRingIfPending();
            double* shape = stackalloc double[12];
            Write(shape, rrect);
            int count = boxShadows.Count;
            var shadows = stackalloc FerroShadow[Math.Max(count, 1)];
            for (int i = 0; i < count; i++)
            {
                var shadow = boxShadows[i];
                shadows[i] = new FerroShadow { OffsetX = shadow.OffsetX, OffsetY = shadow.OffsetY, Blur = shadow.Blur, Spread = shadow.Spread, Argb = shadow.Color.ToUInt32(), IsInset = shadow.IsInset ? 1 : 0 };
            }
            FerroImports.DrawRectangle(_ctx, shape, &fill, &stroke, shadows, count);
        }

        protected override void DrawEllipseCore(IBrush? brush, IPen? pen, Rect rect)
        {
            if (!FerroNative.IsAvailable) return;
            var (fill, stroke) = (NativeMedia.Paint(brush), NativeMedia.Stroke(pen));
            FlushRingIfPending();
            FerroImports.DrawEllipse(_ctx, rect.X, rect.Y, rect.Width, rect.Height, &fill, &stroke);
        }

        protected override void DrawLineCore(IPen pen, Point p1, Point p2)
        {
            if (!FerroNative.IsAvailable) return;
            var stroke = NativeMedia.Stroke(pen);
            FlushRingIfPending();
            FerroImports.DrawLine(_ctx, p1.X, p1.Y, p2.X, p2.Y, &stroke);
        }

        protected override void DrawGeometryCore(IBrush? brush, IPen? pen, Platform.IGeometryImpl geometry) { }
        protected override void DrawGeometryCore(IBrush? brush, IPen? pen, Geometry geometry)
        {
            if (!FerroNative.IsAvailable || geometry is null) return;
            var (fill, stroke) = (NativeMedia.Paint(brush), NativeMedia.Stroke(pen));
            FlushRingIfPending();
            FerroImports.DrawGeometry(_ctx, geometry.FerroHandle, &fill, &stroke);
        }

        internal override void DrawNativeImage(ulong image, Rect source, Rect destination)
        {
            if (!FerroNative.IsAvailable || image == 0) return;
            FlushRingIfPending();
            double* rects = stackalloc double[] { source.X, source.Y, source.Width, source.Height, destination.X, destination.Y, destination.Width, destination.Height };
            FerroImports.DrawImage(_ctx, image, rects);
        }

        public override void DrawGlyphRun(IBrush? foreground, GlyphRun glyphRun) => glyphRun.Native.Draw(this, default, foreground);

        internal override int DrawNativeText(long text, Point origin, FerroPaint* foreground)
        {
            if (!FerroNative.IsAvailable) return 0;
            FlushRingIfPending();
            int own = FerroImports.TextDraw(_ctx, text, origin.X, origin.Y, foreground);
            FerroNative.Check(Math.Min(own, 0));
            return own;
        }

        public override void Custom(Rendering.SceneGraph.ICustomDrawOperation custom)
        {
            if (custom is null || !FerroNative.IsAvailable) return;
            FlushRingIfPending();
            var b = custom.Bounds;
            FerroCustomDrawBridge.EnqueueCustomDraw(_ctx, b.X, b.Y, b.Width, b.Height, custom);
        }

        protected override void PushOpacityCore(double opacity) { FlushRingIfPending(); FerroNative.DrawPushOpacity(_ctx, opacity); }
        protected override void PushClipCore(Rect clip) { FlushRingIfPending(); FerroNative.DrawPushClip(_ctx, clip.X, clip.Y, clip.Width, clip.Height); }
        protected override void PushTransformCore(Matrix matrix)
        {
            FlushRingIfPending();
            FerroNative.DrawPushTransform(_ctx, matrix.M11, matrix.M12, matrix.M21, matrix.M22, matrix.M31, matrix.M32);
        }

        protected override void PushClipCore(RoundedRect clip)
        {
            FlushRingIfPending();
            double* shape = stackalloc double[12];
            Write(shape, clip);
            FerroImports.PushRoundedClip(_ctx, shape);
        }

        protected override void PushGeometryClipCore(Geometry clip) { FlushRingIfPending(); FerroImports.PushGeometryClip(_ctx, clip.FerroHandle); }

        protected override void PushOpacityMaskCore(IBrush mask, Rect bounds)
        {
            var paint = NativeMedia.Paint(mask);
            FlushRingIfPending();
            FerroImports.PushOpacityMask(_ctx, &paint, bounds.X, bounds.Y, bounds.Width, bounds.Height);
        }

        protected override void PushEffectCore(IEffect effect, Rect bounds)
        {
            var handle = NativeMedia.HandleOf(effect);
            FlushRingIfPending();
            FerroImports.PushEffect(_ctx, handle, bounds.X, bounds.Y, bounds.Width, bounds.Height);
        }

        protected override void PushRenderOptionsCore(RenderOptions options)
        {
            FlushRingIfPending();
            FerroImports.PushRenderOptions(_ctx, (int)options.TextRenderingMode, (int)options.BitmapInterpolationMode, (int)options.EdgeMode, (int)options.BitmapBlendingMode,
                options.RequiresFullOpacityHandling is { } full ? full ? 1 : 0 : -1);
        }

        protected override void PushTextOptionsCore(TextOptions options)
        {
            FlushRingIfPending();
            FerroImports.PushTextOptions(_ctx, (int)options.TextRenderingMode, (int)options.TextHintingMode, (int)options.BaselinePixelAlignment);
        }

        protected override void PopOpacityCore() => PopStateCore();
        protected override void PopClipCore() => PopStateCore();
        protected override void PopGeometryClipCore() => PopStateCore();
        protected override void PopOpacityMaskCore() => PopStateCore();
        protected override void PopTransformCore() => PopStateCore();
        protected override void PopRenderOptionsCore() => PopStateCore();
        protected override void PopTextOptionsCore() => PopStateCore();
        protected override void PopEffectCore() => PopStateCore();
        internal override void PopStateCore() { FlushRingIfPending(); FerroNative.DrawPop(_ctx); }

        protected override void DisposeCore()
        {
            if (!_isOwn || _ctx == 0) return;
            FlushRingIfPending();
            FerroImports.DrawingEnd(_ctx);
            _ctx = 0;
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

namespace Avalonia
{
    public static partial class OptionalFeatureProviderExtensions
    {
        public static T? TryGetFeature<T>(this IOptionalFeatureProvider provider) where T : class
            => provider?.TryGetFeature(typeof(T)) as T;

        public static bool TryGetFeature<T>(this IOptionalFeatureProvider provider, out T rv) where T : class
        {
            rv = (provider?.TryGetFeature(typeof(T)) as T)!;
            return rv != null;
        }
    }
}

namespace Avalonia.Threading
{
    public readonly partial struct DispatcherPriority
    {
        public int Value { get; }
        private DispatcherPriority(int value) => Value = value;

        public static readonly DispatcherPriority Default = new(0);
        internal static readonly DispatcherPriority MinimumForegroundPriority = Default;
        public static readonly DispatcherPriority Input = new(-1);
        public static readonly DispatcherPriority Background = new(-2);
        public static readonly DispatcherPriority ContextIdle = new(-3);
        public static readonly DispatcherPriority ApplicationIdle = new(-4);
        public static readonly DispatcherPriority SystemIdle = new(-5);
        internal static readonly DispatcherPriority MinimumActiveValue = SystemIdle;
        public static readonly DispatcherPriority Inactive = new(-6);
        internal static readonly DispatcherPriority MinValue = Inactive;
        public static readonly DispatcherPriority Invalid = new(-7);
        public static readonly DispatcherPriority Loaded = new(1);
        public static readonly DispatcherPriority UiThreadRender = new(2);
        internal static readonly DispatcherPriority AfterRender = new(3);
        public static readonly DispatcherPriority Render = new(4);
        public static readonly DispatcherPriority BeforeRender = new(5);
        public static readonly DispatcherPriority AsyncRenderTargetResize = new(6);
        public static readonly DispatcherPriority DataBind = new(7);
        public static readonly DispatcherPriority Normal = new(8);
        public static readonly DispatcherPriority Send = new(9);
        public static readonly DispatcherPriority MaxValue = Send;

        public static DispatcherPriority FromValue(int value)
        {
            if (value < MinValue.Value || value > MaxValue.Value)
                throw new ArgumentOutOfRangeException(nameof(value));
            return new DispatcherPriority(value);
        }

        public static implicit operator int(DispatcherPriority priority) => priority.Value;
        public static implicit operator DispatcherPriority(int value) => FromValue(value);
        public bool Equals(DispatcherPriority other) => Value == other.Value;
        public override bool Equals(object? obj) => obj is DispatcherPriority other && Equals(other);
        public override int GetHashCode() => Value.GetHashCode();
        public static bool operator ==(DispatcherPriority left, DispatcherPriority right) => left.Value == right.Value;
        public static bool operator !=(DispatcherPriority left, DispatcherPriority right) => left.Value != right.Value;
        public static bool operator <(DispatcherPriority left, DispatcherPriority right) => left.Value < right.Value;
        public static bool operator >(DispatcherPriority left, DispatcherPriority right) => left.Value > right.Value;
        public static bool operator <=(DispatcherPriority left, DispatcherPriority right) => left.Value <= right.Value;
        public static bool operator >=(DispatcherPriority left, DispatcherPriority right) => left.Value >= right.Value;
        public int CompareTo(DispatcherPriority other) => Value.CompareTo(other.Value);
        public static void Validate(DispatcherPriority priority, string parameterName)
        {
            if (priority < Inactive || priority > MaxValue)
                throw new ArgumentException("Invalid DispatcherPriority value", parameterName);
        }
        public override string ToString() => Value switch
        {
            -7 => nameof(Invalid),
            -6 => nameof(Inactive),
            -5 => nameof(SystemIdle),
            -4 => nameof(ApplicationIdle),
            -3 => nameof(ContextIdle),
            -2 => nameof(Background),
            -1 => nameof(Input),
            0 => nameof(Default),
            1 => nameof(Loaded),
            2 => nameof(UiThreadRender),
            3 => nameof(AfterRender),
            4 => nameof(Render),
            5 => nameof(BeforeRender),
            6 => nameof(AsyncRenderTargetResize),
            7 => nameof(DataBind),
            8 => nameof(Normal),
            9 => nameof(Send),
            _ => Value.ToString(),
        };
    }

    public partial class DispatcherFrame
    {
        private readonly Dispatcher _dispatcher;
        private readonly bool _exitWhenRequested;
        private volatile bool _continue = true;

        public DispatcherFrame() : this(true) { }

        public DispatcherFrame(bool exitWhenRequested)
        {
            _exitWhenRequested = exitWhenRequested;
            _dispatcher = Dispatcher.CurrentDispatcher;
        }

        public bool Continue
        {
            get => _continue;
            set
            {
                _continue = value;
                if (value) return;
                _dispatcher.SignalWakeup();
                Ended?.Invoke();
            }
        }

        public Dispatcher Dispatcher => _dispatcher;
        internal bool ExitWhenRequested => _exitWhenRequested;
    }

    public partial class Dispatcher
    {
        private sealed class QueuedJob
        {
            public readonly int Priority;
            public readonly long Sequence;
            public readonly Action Work;
            public readonly ExecutionContext? Context;

            public QueuedJob(int priority, long sequence, Action work, ExecutionContext? context)
            {
                Priority = priority;
                Sequence = sequence;
                Work = work;
                Context = context;
            }
        }

        private static readonly Dispatcher s_ui = new(Thread.CurrentThread);
        [ThreadStatic] private static Dispatcher? t_current;
        private readonly Thread _thread;
        private Thread? _testUiThread;
        private Thread? _pumpingThread;
        private readonly object _queueLock = new();
        private readonly List<QueuedJob> _queue = new();
        private long _nextSeq;
        internal static Action<Action>? UiPostBridge;

        private Dispatcher(Thread thread) { _thread = thread; }
        static Dispatcher() { UIThread = s_ui; }

        public static Dispatcher CurrentDispatcher
        {
            get
            {
                if (s_ui.CheckAccess()) return s_ui;
                return t_current ??= new Dispatcher(Thread.CurrentThread);
            }
        }

        public Thread Thread => _pumpingThread ?? _testUiThread ?? _thread;
        internal bool HasStrictThreadAffinity => _testUiThread != null;

        internal Thread? SetUiThreadForTest(Thread? thread)
        {
            var prev = _testUiThread;
            _testUiThread = thread;
            return prev;
        }

        internal void SignalWakeup()
        {
            lock (_queueLock)
                Monitor.PulseAll(_queueLock);
        }

        public bool CheckAccess()
        {
            if (_pumpingThread != null) return Thread.CurrentThread == _pumpingThread;
            if (_testUiThread != null) return Thread.CurrentThread == _testUiThread;
            if (!ReferenceEquals(this, s_ui)) return Thread.CurrentThread == _thread;
            return FerroNative.IsAvailable ? FerroNative.IsUiThread : Thread.CurrentThread == _thread;
        }

        public void VerifyAccess() { if (!CheckAccess()) throw new InvalidOperationException("Call from invalid thread."); }

        private void EnqueueJob(DispatcherPriority priority, Action work, bool captureExecutionContext)
        {
            var ec = captureExecutionContext ? ExecutionContext.Capture() : null;
            lock (_queueLock)
            {
                _queue.Add(new QueuedJob(priority.Value, ++_nextSeq, work, ec));
                Monitor.PulseAll(_queueLock);
            }
            if (!ReferenceEquals(this, s_ui)) return;
            Place(priority.Value);
            if (_pumpingThread == null && UiPostBridge is { } bridge && !CheckAccess()) bridge(() => RunJobs());
        }

        private QueuedJob? TryDequeueJob(int minPriority)
        {
            lock (_queueLock)
            {
                int bestIdx = -1;
                QueuedJob? best = null;
                for (int i = 0; i < _queue.Count; i++)
                {
                    var item = _queue[i];
                    if (item.Priority < minPriority) continue;
                    if (best == null || item.Priority > best.Priority || (item.Priority == best.Priority && item.Sequence < best.Sequence))
                    {
                        best = item;
                        bestIdx = i;
                    }
                }
                if (bestIdx >= 0)
                    _queue.RemoveAt(bestIdx);
                return best;
            }
        }

        private static void InvokeWithLiveUiCulture(Action callback, ExecutionContext? capturedEc)
        {
            if (capturedEc == null)
            {
                callback();
                return;
            }

            var thread = Thread.CurrentThread;
            var liveCulture = thread.CurrentCulture;
            var liveUiCulture = thread.CurrentUICulture;
            CultureInfo afterCulture = liveCulture;
            CultureInfo afterUiCulture = liveUiCulture;

            ExecutionContext.Run(capturedEc, static state =>
            {
                var (cb, c, uic, setAfter) = ((Action, CultureInfo, CultureInfo, Action<CultureInfo, CultureInfo>))state!;
                var t = Thread.CurrentThread;
                t.CurrentCulture = c;
                t.CurrentUICulture = uic;
                try
                {
                    cb();
                }
                finally
                {
                    setAfter(t.CurrentCulture, t.CurrentUICulture);
                }
            }, (callback, liveCulture, liveUiCulture, (Action<CultureInfo, CultureInfo>)((c, uic) =>
            {
                afterCulture = c;
                afterUiCulture = uic;
            })));

            thread.CurrentCulture = afterCulture;
            thread.CurrentUICulture = afterUiCulture;
        }

        public void PushFrame(DispatcherFrame frame)
        {
            if (frame is null) throw new ArgumentNullException(nameof(frame));
            if (_disabled != 0) throw new InvalidOperationException("No loop can run while the dispatcher is disabled.");
            if (!frame.Continue || PushNativeFrame(frame)) return;
            var prevPump = _pumpingThread;
            _pumpingThread = Thread.CurrentThread;
            try
            {
                while (frame.Continue)
                {
                    var job = TryDequeueJob(DispatcherPriority.MinValue.Value);
                    if (job != null)
                    {
                        Run(job);
                        continue;
                    }
                    if (ReferenceEquals(this, s_ui) && FerroNative.IsAvailable) FerroNative.RunNativeJobs();

                    lock (_queueLock)
                    {
                        if (frame.Continue && _queue.Count == 0)
                            Monitor.Wait(_queueLock, 5);
                    }
                }
            }
            finally
            {
                _pumpingThread = prevPump;
            }
        }

        public void RunJobs(DispatcherPriority? priority = null)
            => RunJobs(priority, CancellationToken.None);

        internal void RunJobs(DispatcherPriority? priority, CancellationToken cancellationToken)
        {
            int minPrio = priority?.Value ?? DispatcherPriority.MinValue.Value;
            bool isNative = ReferenceEquals(this, s_ui) && FerroNative.IsAvailable && FerroNative.IsUiThread;
            if (isNative && !cancellationToken.CanBeCanceled) RunNativeJobs(minPrio);
            // What has no place among the jobs of FerroUI, as one from before FerroUI began.
            while (!cancellationToken.IsCancellationRequested)
            {
                var job = TryDequeueJob(minPrio);
                if (job == null) break;
                Run(job);
            }
            if (isNative && cancellationToken.CanBeCanceled) RunNativeJobs(minPrio);
        }

        public void Invoke(Action callback) => Invoke(callback, DispatcherPriority.Send);

        public void Invoke(Action callback, DispatcherPriority priority)
        {
            if (callback is null) throw new ArgumentNullException(nameof(callback));
            if (CheckAccess())
            {
                callback();
                return;
            }
            InvokeAsync(callback, priority).Wait();
        }

        public TResult Invoke<TResult>(Func<TResult> callback) => Invoke(callback, DispatcherPriority.Send);

        public TResult Invoke<TResult>(Func<TResult> callback, DispatcherPriority priority)
        {
            if (callback is null) throw new ArgumentNullException(nameof(callback));
            if (CheckAccess())
                return callback();
            var op = InvokeAsync(callback, priority);
            op.Wait();
            return op.Result;
        }

        public DispatcherOperation InvokeAsync(Action callback)
            => InvokeAsync(callback, DispatcherPriority.Normal);

        public DispatcherOperation InvokeAsync(Action callback, DispatcherPriority priority)
        {
            if (callback is null) throw new ArgumentNullException(nameof(callback));
            var tcs = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
            Action work = () =>
            {
                try { callback(); tcs.TrySetResult(); }
                catch (Exception ex) { tcs.TrySetException(ex); }
            };
            EnqueueJob(priority, work, captureExecutionContext: true);
            return new DispatcherOperation(this, priority, tcs.Task);
        }

        public DispatcherOperation InvokeAsync(Action callback, DispatcherPriority priority, CancellationToken cancellationToken)
        {
            if (cancellationToken.IsCancellationRequested)
                return new DispatcherOperation(this, priority, Task.FromCanceled(cancellationToken));
            return InvokeAsync(callback, priority);
        }

        public DispatcherOperation<TResult> InvokeAsync<TResult>(Func<TResult> callback)
            => InvokeAsync(callback, DispatcherPriority.Normal);

        public DispatcherOperation<TResult> InvokeAsync<TResult>(Func<TResult> callback, DispatcherPriority priority)
        {
            if (callback is null) throw new ArgumentNullException(nameof(callback));
            var tcs = new TaskCompletionSource<TResult>(TaskCreationOptions.RunContinuationsAsynchronously);
            Action work = () =>
            {
                try { tcs.TrySetResult(callback()); }
                catch (Exception ex) { tcs.TrySetException(ex); }
            };
            EnqueueJob(priority, work, captureExecutionContext: true);
            return new DispatcherOperation<TResult>(this, priority, tcs.Task);
        }

        public DispatcherOperation<TResult> InvokeAsync<TResult>(Func<TResult> callback, DispatcherPriority priority, CancellationToken cancellationToken)
        {
            if (cancellationToken.IsCancellationRequested)
                return new DispatcherOperation<TResult>(this, priority, Task.FromCanceled<TResult>(cancellationToken));
            return InvokeAsync(callback, priority);
        }

        public Task InvokeAsync(Func<Task> callback)
            => InvokeAsync(callback, DispatcherPriority.Normal);

        public Task InvokeAsync(Func<Task> callback, DispatcherPriority priority)
        {
            if (callback is null) throw new ArgumentNullException(nameof(callback));
            return InvokeAsync<Task>(callback, priority).GetTask().Unwrap();
        }

        public Task<TResult> InvokeAsync<TResult>(Func<Task<TResult>> action)
            => InvokeAsync(action, DispatcherPriority.Normal);

        public Task<TResult> InvokeAsync<TResult>(Func<Task<TResult>> action, DispatcherPriority priority)
        {
            if (action is null) throw new ArgumentNullException(nameof(action));
            return InvokeAsync<Task<TResult>>(action, priority).GetTask().Unwrap();
        }

        public void Post(Action action, DispatcherPriority priority = default)
        {
            if (action is null) return;
            EnqueueJob(priority, action, captureExecutionContext: true);
        }

        public void Post(SendOrPostCallback action, object? arg, DispatcherPriority priority = default)
        {
            if (action is null) return;
            EnqueueJob(priority, () => action(arg), captureExecutionContext: true);
        }
    }

    public partial class DispatcherOperation
    {
        private readonly Dispatcher? _dispatcher;
        private readonly Task _task = Task.CompletedTask;

        internal DispatcherOperation(Dispatcher dispatcher, DispatcherPriority priority, Task task)
        {
            _dispatcher = dispatcher;
            Priority = priority;
            _task = task;
        }

        public Dispatcher Dispatcher => _dispatcher ?? Dispatcher.UIThread;
        public DispatcherOperationStatus Status => _task.IsCompleted ? DispatcherOperationStatus.Completed : DispatcherOperationStatus.Pending;
        public Task GetTask() => _task;
        protected virtual Task GetTaskCore() => _task;
        public System.Runtime.CompilerServices.TaskAwaiter GetAwaiter() => _task.GetAwaiter();
        public void Wait() => _task.Wait();
        public void Wait(TimeSpan timeout) => _task.Wait(timeout);

        /// <summary>Keeps the work from running, if it has not begun.</summary>
        internal Func<bool>? Cancel;
        public bool Abort() => Cancel?.Invoke() == true;
    }

    public partial class DispatcherOperation<T>
    {
        private readonly Task<T> _typedTask;

        public DispatcherOperation(Dispatcher dispatcher, DispatcherPriority priority, Func<T> callback)
            : base(dispatcher, priority, Task.CompletedTask)
        {
            var res = callback != null ? callback() : default!;
            _typedTask = Task.FromResult(res);
        }

        internal DispatcherOperation(Dispatcher dispatcher, DispatcherPriority priority, T result)
            : base(dispatcher, priority, Task.CompletedTask)
        {
            _typedTask = Task.FromResult(result);
        }

        internal DispatcherOperation(Dispatcher dispatcher, DispatcherPriority priority, Task<T> task)
            : base(dispatcher, priority, task)
        {
            _typedTask = task;
        }

        public T Result => _typedTask.GetAwaiter().GetResult();
        public new Task<T> GetTask() => _typedTask;
        protected override Task GetTaskCore() => _typedTask;
        public new System.Runtime.CompilerServices.TaskAwaiter<T> GetAwaiter() => _typedTask.GetAwaiter();
    }
}

namespace Avalonia.Platform
{
}
