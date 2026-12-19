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

        public Classes Classes => _classes ??= new Classes { Owner = this };
        protected IPseudoClasses PseudoClasses => Classes;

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
                if (_parent != null) return _parent.DataContext;
                if (this is Visual v && v.VisualParent is StyledElement vp) return vp.DataContext;
                return null;
            }
            set => SetValue(DataContextProperty, value);
        }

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
                        if (!se.Classes.Contains(name))
                            se.Classes.Add(name);
                    }
                    else
                    {
                        se.Classes.Remove(name);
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
            if (_parent != null) return _parent;
            if (this is Visual v && v.VisualParent is IStyleHost vh) return vh;
            return null;
        }

        public ControlTheme? Theme { get => GetValue(ThemeProperty); set => SetValue(ThemeProperty, value); }
        private ThemeVariant? _localThemeVariant;
        public ThemeVariant ActualThemeVariant => _localThemeVariant ?? _parent?.ActualThemeVariant ?? ThemeVariant.Default;
        internal void SetLocalThemeVariant(ThemeVariant? variant) { _localThemeVariant = variant; RaiseActualThemeVariantChanged(); }

        public event EventHandler? DataContextChanged;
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

            OnAttachedToLogicalTree(e);
            AttachedToLogicalTree?.Invoke(this, e);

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

        internal void SetLogicalParent(StyledElement? parent)
        {
            if (ReferenceEquals(_parent, parent)) return;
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
            InheritanceParent = parent;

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

            if (!hasOwnDc)
            {
                object? newDc = (dcBit != 0 && (_effectiveInheritedMask & dcBit) == 0 && (this is not Visual v1 || v1.VisualParent == null)) ? null : DataContext;
                if (!Equals(oldDc, newDc))
                    RaiseDataContext3Phase();
            }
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
                targets[i].OnDataContextChanged(EventArgs.Empty);
            for (int i = targets.Count - 1; i >= 0; i--)
                targets[i].OnDataContextEndUpdate();
        }

        private static void CollectDataContextTargets(StyledElement node, List<StyledElement> targets, bool isRoot)
        {
            if (!isRoot && node.IsSet(DataContextProperty)) return;
            targets.Add(node);
            if (node._logicalChildren == null) return;
            for (int i = 0; i < node._logicalChildren.Count; i++)
            {
                if (node._logicalChildren[i] is StyledElement child)
                    CollectDataContextTargets(child, targets, isRoot: false);
            }
        }

        internal void RaiseDataContextChanged() => RaiseDataContext3Phase();

        internal void RaiseActualThemeVariantChanged()
        {
            ActualThemeVariantChanged?.Invoke(this, EventArgs.Empty);
            if (_logicalChildren == null) return;
            for (int i = 0; i < _logicalChildren.Count; i++)
            {
                if (_logicalChildren[i] is StyledElement se)
                    se.RaiseActualThemeVariantChanged();
            }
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
                    if (this is Layoutable layoutable)
                        layoutable.InvalidateMeasure();
                }
            }
            else if (change.Property.Name.StartsWith("Classes.", StringComparison.Ordinal))
            {
                var clsName = change.Property.Name["Classes.".Length..];
                if (change.NewValue is true)
                {
                    if (!Classes.Contains(clsName))
                        Classes.Add(clsName);
                }
                else
                {
                    Classes.Remove(clsName);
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
            if (_initCount > 0) return;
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
                for (int i = 0; i < vc.Count; i++)
                {
                    if (_logicalChildren == null || !_logicalChildren.Contains(vc[i]))
                        ((ILogical)vc[i]).NotifyResourcesChanged(e);
                }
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
            var effectiveTheme = theme ?? ActualThemeVariant;
            if (TryGetResource(key, effectiveTheme, out value))
                return true;
            if (_parent != null && _parent.TryFindResource(key, effectiveTheme, out value))
                return true;
            if (this is Visual v && v.VisualParent is StyledElement vp && !ReferenceEquals(vp, _parent) && vp.TryFindResource(key, effectiveTheme, out value))
                return true;
            if (((IStyleHost)this).StylingParent is IResourceNode sp && !ReferenceEquals(sp, _parent) && sp.TryGetResource(key, effectiveTheme, out value))
                return true;
            if (FerroAppResourceRegistry.TryGetGlobalResource(key, effectiveTheme, out value))
                return true;
            value = null;
            return false;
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

    public partial class Visual
    {
        private AvaloniaList<Visual>? _visualChildren;
        private Visual? _visualParent;
        private Visual? _visualRoot;
        private Rect _bounds;
        internal ulong NativePanelParentHandle;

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
                            child._visualParent = this;
                            if (child.Parent == null && child.InheritanceParent == null)
                                child.InheritanceParent = this;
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

        public Rect Bounds
        {
            get
            {
                // What the native layout gave the element is what is on the screen. The managed layout, whose
                // text sizes are estimates, only answers for elements the native one has not placed.
                var h = FerroHandle;
                if (h != 0 && FerroNative.IsAvailable)
                {
                    var (x, y, w, hgt) = FerroBackendHost.GetElementBounds(h);
                    if (x != 0 || y != 0 || w != 0 || hgt != 0)
                        return new Rect(x, y, w, hgt);
                }
                return _bounds;
            }
            protected set
            {
                var old = _bounds;
                _bounds = value;
                if (old != value)
                    RaisePropertyChanged(BoundsProperty, old, value);
            }
        }

        public virtual void Render(DrawingContext context) { }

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
            NotifyVisualTreeDetached();
            OnDetachedFromVisualTreeCore(args);
        }

        internal void AttachVisualChild(Visual child)
        {
            var list = VisualChildren;
            if (!ReferenceEquals(child._visualParent, this))
                list.Add(child);
            if (!ReferenceEquals(child.Parent, this) && child.Parent == null)
                child.SetLogicalParent(this);
        }

        internal void DetachVisualChild(Visual child)
        {
            _visualChildren?.Remove(child);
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

        internal void OnRenderTransformChanged(Transform? oldTransform, Transform? newTransform)
        {
            oldTransform?.DetachOwner(this);
            newTransform?.AttachOwner(this);
            SyncRenderTransformToNative();
        }

        internal void SyncRenderTransformToNative()
        {
            var h = FerroHandle;
            if (h == 0 || !FerroNative.IsAvailable) return;
            double tx = 0, ty = 0, angleDeg = 0, sx = 1, sy = 1;
            var rt = RenderTransform;
            if (rt is Transform tr)
            {
                tr.AccumulateInto(ref tx, ref ty, ref angleDeg, ref sx, ref sy);
            }
            else if (rt != null)
            {
                var m = rt.Value;
                tx = m.M31;
                ty = m.M32;
                sx = double.Hypot(m.M11, m.M12);
                sy = double.Hypot(m.M21, m.M22);
                if (sx == 0) sx = 1;
                if (sy == 0) sy = 1;
                angleDeg = Math.Atan2(m.M12, m.M11) * (180.0 / Math.PI);
            }
            var ring = FerroSharedRing.GetOrInit();
            if (ring.IsBatching)
                ring.EnqueueSetTransform(h, tx, ty, angleDeg, sx, sy);
            else
                FerroNative.SetTransform(h, tx, ty, angleDeg, sx, sy);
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
        internal readonly record struct ClassHandlerEntry(Type TargetType, Delegate Handler, RoutingStrategies Routes, bool HandledToo, Action<Delegate, object, RoutedEventArgs>? Adapter);

        private readonly string _name;
        private readonly RoutingStrategies _routingStrategies;
        private readonly Type _eventArgsType;
        private readonly Type _ownerType;
        private readonly SimpleSubject<ValueTuple<object, RoutedEventArgs>> _raised = new();
        private readonly SimpleSubject<RoutedEventArgs> _routeFinished = new();
        internal readonly List<ClassHandlerEntry> _classHandlers = new();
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
        public IObservable<ValueTuple<object, RoutedEventArgs>> Raised => _raised;
        public IObservable<RoutedEventArgs> RouteFinished => _routeFinished;

        internal void InvokeRaised(object sender, RoutedEventArgs e) => _raised.OnNext((sender, e));
        internal void InvokeRouteFinished(RoutedEventArgs e) => _routeFinished.OnNext(e);

        public IDisposable AddClassHandler(
            Type targetType,
            EventHandler<RoutedEventArgs> handler,
            RoutingStrategies routes = RoutingStrategies.Direct | RoutingStrategies.Bubble,
            bool handledEventsToo = false)
        {
            var entry = new ClassHandlerEntry(targetType, handler, routes, handledEventsToo, null);
            lock (_classHandlers) _classHandlers.Add(entry);
            return new ClassHandlerDisp(this, entry);
        }

        internal IDisposable AddClassHandlerInternal(ClassHandlerEntry entry)
        {
            lock (_classHandlers) _classHandlers.Add(entry);
            return new ClassHandlerDisp(this, entry);
        }

        private sealed class ClassHandlerDisp(RoutedEvent owner, ClassHandlerEntry entry) : IDisposable
        {
            public void Dispose() { lock (owner._classHandlers) owner._classHandlers.Remove(entry); }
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
        private readonly record struct RouteItem(Interactive Target, Delegate? Handler, RoutingStrategies Routes, bool HandledToo, Action<Delegate, object, RoutedEventArgs>? Adapter, bool IsClassMarker);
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
            _route.Add(new RouteItem(target, handler, routes, handledEventsToo, adapter, false));
        }

        public void AddClassHandler(Interactive target)
        {
            _route.Add(new RouteItem(target, null, RoutingStrategies.Direct | RoutingStrategies.Tunnel | RoutingStrategies.Bubble, true, null, true));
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
                InvokeTargets(RoutingStrategies.Direct, reverse: false, source, e);
            }
            else
            {
                if ((strategies & RoutingStrategies.Tunnel) != 0)
                {
                    e.Route = RoutingStrategies.Tunnel;
                    InvokeTargets(RoutingStrategies.Tunnel, reverse: true, source, e);
                }
                if ((strategies & RoutingStrategies.Bubble) != 0)
                {
                    e.Route = RoutingStrategies.Bubble;
                    InvokeTargets(RoutingStrategies.Bubble, reverse: false, source, e);
                }
                else if ((strategies & RoutingStrategies.Direct) != 0)
                {
                    e.Route = RoutingStrategies.Direct;
                    InvokeTargets(RoutingStrategies.Direct, reverse: false, source, e);
                }
            }

            _event.InvokeRouteFinished(e);
        }

        private static void InvokeDelegate(Delegate handler, Interactive target, RoutedEventArgs e)
        {
            try
            {
                handler.DynamicInvoke(target, e);
            }
            catch (System.Reflection.TargetInvocationException tie) when (tie.InnerException != null)
            {
                System.Runtime.ExceptionServices.ExceptionDispatchInfo.Capture(tie.InnerException).Throw();
            }
        }

        private void InvokeTargets(RoutingStrategies phase, bool reverse, Interactive source, RoutedEventArgs e)
        {
            // Group items by target in route order (source -> root for Bubble/Direct, root -> source for Tunnel).
            var targets = new List<Interactive>();
            var seen = new HashSet<Interactive>();
            for (int i = 0; i < _route.Count; i++)
            {
                var t = _route[i].Target;
                if (phase == RoutingStrategies.Direct && !ReferenceEquals(t, source)) continue;
                if (seen.Add(t)) targets.Add(t);
            }
            if (reverse) targets.Reverse();

            RoutedEvent.ClassHandlerEntry[] classHandlers;
            lock (_event._classHandlers)
                classHandlers = _event._classHandlers.Count > 0 ? _event._classHandlers.ToArray() : Array.Empty<RoutedEvent.ClassHandlerEntry>();

            foreach (var target in targets)
            {
                // 1. Class handlers & Raised observable for this target
                for (int c = 0; c < classHandlers.Length; c++)
                {
                    var ch = classHandlers[c];
                    if ((ch.Routes & phase) == 0) continue;
                    if (e.Handled && !ch.HandledToo) continue;
                    if (!ch.TargetType.IsInstanceOfType(target)) continue;
                    if (ch.Adapter != null) ch.Adapter(ch.Handler, target, e);
                    else InvokeDelegate(ch.Handler, target, e);
                }
                if (_event.HasRaisedSubscriptions)
                    _event.InvokeRaised(target, e);

                // 2. Instance handlers registered on this target (in registration order)
                for (int i = 0; i < _route.Count; i++)
                {
                    var item = _route[i];
                    if (item.IsClassMarker || !ReferenceEquals(item.Target, target)) continue;
                    if ((item.Routes & phase) == 0) continue;
                    if (e.Handled && !item.HandledToo) continue;
                    if (item.Adapter != null) item.Adapter(item.Handler!, target, e);
                    else if (item.Handler != null) InvokeDelegate(item.Handler, target, e);
                }
            }
        }

        public void Dispose() => _route.Clear();
    }

    public partial class Interactive
    {
        private Dictionary<RoutedEvent, List<(Delegate Handler, RoutingStrategies Routes, bool HandledToo)>>? _handlers;
        private Dictionary<long, FerroEventSubscription>? _nativeSubs;

        internal virtual bool ShouldBridgeNativeEvent(RoutedEvent routedEvent) => true;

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

            var handle = FerroHandle;
            if (handle != 0
                && routedEvent.FerroEventId > 0
                && routedEvent.EventArgsType == typeof(RoutedEventArgs)
                && routedEvent.Name is not ("Loaded" or "Unloaded")
                && ShouldBridgeNativeEvent(routedEvent)
                && FerroNative.IsAvailable)
            {
                _nativeSubs ??= new Dictionary<long, FerroEventSubscription>(2);
                if (!_nativeSubs.ContainsKey(routedEvent.FerroEventId))
                {
                    var ev = routedEvent;
                    var weakSelf = new WeakReference<Interactive>(this);
                    try
                    {
                        _nativeSubs[ev.FerroEventId] = FerroDispatcher.Subscribe(handle, ev.FerroEventId, (_, _) =>
                        {
                            if (weakSelf.TryGetTarget(out var self))
                                self.RaiseEvent(new RoutedEventArgs(ev, self));
                        });
                    }
                    catch (FerroInteropException)
                    {
                        // Attached routed event on an ancestor class (e.g., Button.Click on Panel): managed bubbling handles it.
                    }
                }
            }
        }

        public void AddHandler<TEventArgs>(RoutedEvent<TEventArgs> routedEvent, EventHandler<TEventArgs> handler, RoutingStrategies routes = RoutingStrategies.Direct | RoutingStrategies.Bubble, bool handledEventsToo = false)
            where TEventArgs : RoutedEventArgs
            => AddHandler((RoutedEvent)routedEvent, (Delegate)handler, routes, handledEventsToo);

        public void RemoveHandler(RoutedEvent routedEvent, Delegate handler)
        {
            if (routedEvent is null || handler is null || _handlers == null) return;
            if (_handlers.TryGetValue(routedEvent, out var list))
            {
                list.RemoveAll(x => Equals(x.Handler, handler));
                if (list.Count == 0 && routedEvent.FerroEventId > 0 && _nativeSubs != null && _nativeSubs.Remove(routedEvent.FerroEventId, out var sub))
                {
                    sub.Dispose();
                }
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
        public bool IsCompleted => _isCompleted;
        public void Complete() => _isCompleted = true;
        public void Register(string name, object element) => _names[name] = element;
        public object? Find(string name) => _names.TryGetValue(name, out var o) ? o : null;
        public static INameScope? GetNameScope(StyledElement styled) => styled.GetValue(NameScopeProperty);
        public static void SetNameScope(StyledElement styled, INameScope? value) => styled.SetValue(NameScopeProperty, value!);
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

        private static uint BrushArgb(IBrush? b)
        {
            if (b is ISolidColorBrush sb)
            {
                uint argb = sb.Color.ToUInt32();
                if (sb.Opacity < 1.0)
                {
                    byte a = (byte)Math.Clamp(Math.Round(((argb >> 24) & 0xFF) * sb.Opacity), 0, 255);
                    argb = ((uint)a << 24) | (argb & 0x00FFFFFFu);
                }
                return argb;
            }
            if (b is IGradientBrush gb && gb.GradientStops is { Count: > 0 } stops)
            {
                // Pick the most opaque stop (e.g., Sparkline top gradient stop)
                var c = stops[0].Color;
                for (int i = 1; i < stops.Count; i++)
                    if (stops[i].Color.A > c.A) c = stops[i].Color;
                return c.ToUInt32();
            }
            return 0u;
        }

        private static uint PenArgb(IPen? p) => p?.Brush != null ? BrushArgb(p.Brush) : 0u;

        /// <summary>The fill of the next shape: a linear gradient is handed over whole, any other brush as its color.</summary>
        private uint FillArgb(IBrush? brush)
        {
            if (brush is ILinearGradientBrush { GradientStops: { Count: > 0 } stops } gradient)
            {
                int n = stops.Count;
                Span<double> offsets = n <= 16 ? stackalloc double[n] : new double[n];
                Span<uint> colors = n <= 16 ? stackalloc uint[n] : new uint[n];
                for (int i = 0; i < n; i++)
                {
                    offsets[i] = stops[i].Offset;
                    colors[i] = stops[i].Color.ToUInt32();
                }
                var (start, end) = (gradient.StartPoint, gradient.EndPoint);
                FerroNative.FillLinearGradient(
                    _ctx, [start.Point.X, start.Point.Y, end.Point.X, end.Point.Y],
                    start.Unit == RelativeUnit.Absolute, end.Unit == RelativeUnit.Absolute,
                    (int)gradient.SpreadMethod, gradient.Opacity, offsets, colors);
            }
            return BrushArgb(brush);
        }

        protected override void DrawRectangleCore(IBrush? brush, IPen? pen, RoundedRect rrect, BoxShadows boxShadows = default)
        {
            if (!FerroNative.IsAvailable) return;
            var r = rrect.Rect;
            double rx = rrect.RadiiTopLeft.X;
            double ry = rrect.RadiiTopLeft.Y;
            var ring = FerroSharedRing.TryGetExisting();
            if (ring != null && ring.IsBatching && brush is not IGradientBrush)
            {
                if (rx > 0 || ry > 0)
                    ring.EnqueueDrawRoundedRect(_ctx, r.X, r.Y, r.Width, r.Height, rx, ry, BrushArgb(brush), PenArgb(pen), pen?.Thickness ?? 0);
                else
                    ring.EnqueueDrawRect(_ctx, r.X, r.Y, r.Width, r.Height, BrushArgb(brush), PenArgb(pen), pen?.Thickness ?? 0);
            }
            else
            {
                FlushRingIfPending();
                FerroNative.DrawRect(_ctx, r.X, r.Y, r.Width, r.Height, rx, ry, FillArgb(brush), PenArgb(pen), pen?.Thickness ?? 0);
            }
        }

        protected override void DrawEllipseCore(IBrush? brush, IPen? pen, Rect rect)
        {
            if (!FerroNative.IsAvailable) return;
            FlushRingIfPending();
            FerroNative.DrawEllipse(_ctx, rect.Center.X, rect.Center.Y, rect.Width * 0.5, rect.Height * 0.5, FillArgb(brush), PenArgb(pen), pen?.Thickness ?? 0);
        }

        protected override void DrawLineCore(IPen pen, Point p1, Point p2)
        {
            if (!FerroNative.IsAvailable) return;
            FlushRingIfPending();
            FerroNative.DrawLine(_ctx, p1.X, p1.Y, p2.X, p2.Y, PenArgb(pen), pen.Thickness);
        }

        protected override void DrawGeometryCore(IBrush? brush, IPen? pen, Platform.IGeometryImpl geometry) { }
        protected override void DrawGeometryCore(IBrush? brush, IPen? pen, Geometry geometry)
        {
            if (!FerroNative.IsAvailable || geometry is null) return;
            FlushRingIfPending();
            if (geometry is StreamGeometry sg)
            {
                var span = sg.GetUtf8PathSpan();
                if (!span.IsEmpty)
                    FerroNative.DrawPathUtf8(_ctx, span, FillArgb(brush), PenArgb(pen), pen?.Thickness ?? 0);
                return;
            }
            if (!string.IsNullOrEmpty(geometry.PathData))
                FerroNative.DrawPath(_ctx, geometry.PathData, FillArgb(brush), PenArgb(pen), pen?.Thickness ?? 0);
        }

        public override void DrawGlyphRun(IBrush? foreground, GlyphRun glyphRun) { }
        public override void Custom(Rendering.SceneGraph.ICustomDrawOperation custom)
        {
            if (custom is null || !FerroNative.IsAvailable) return;
            FlushRingIfPending();
            var b = custom.Bounds;
            FerroCustomDrawBridge.EnqueueCustomDraw(_ctx, b.X, b.Y, b.Width, b.Height, custom);
        }
        protected override void PushOpacityCore(double opacity) { if (FerroNative.IsAvailable) { FlushRingIfPending(); FerroNative.DrawPushOpacity(_ctx, opacity); } }
        protected override void PopOpacityCore() { if (FerroNative.IsAvailable) { FlushRingIfPending(); FerroNative.DrawPop(_ctx); } }
        protected override void PushClipCore(Rect clip) { if (FerroNative.IsAvailable) { FlushRingIfPending(); FerroNative.DrawPushClip(_ctx, clip.X, clip.Y, clip.Width, clip.Height); } }
        protected override void PushClipCore(RoundedRect clip) => PushClipCore(clip.Rect);
        protected override void PopClipCore() { if (FerroNative.IsAvailable) { FlushRingIfPending(); FerroNative.DrawPop(_ctx); } }
        protected override void PushGeometryClipCore(Geometry clip) { }
        protected override void PopGeometryClipCore() { }
        protected override void PushOpacityMaskCore(IBrush mask, Rect bounds) { }
        protected override void PopOpacityMaskCore() { }
        protected override void PushTransformCore(Matrix matrix)
        {
            if (FerroNative.IsAvailable)
            {
                FlushRingIfPending();
                FerroNative.DrawPushTransform(_ctx, matrix.M11, matrix.M12, matrix.M21, matrix.M22, matrix.M31, matrix.M32);
            }
        }
        protected override void PopTransformCore() { if (FerroNative.IsAvailable) { FlushRingIfPending(); FerroNative.DrawPop(_ctx); } }
        protected override void PushRenderOptionsCore(RenderOptions renderOptions) { }
        protected override void PopRenderOptionsCore() { }
        protected override void PushTextOptionsCore(TextOptions textOptions) { }
        protected override void PopTextOptionsCore() { }
        protected override void PushEffectCore(IEffect effect, Rect clip) { }
        protected override void PopEffectCore() { }
        internal override void PopStateCore() { if (FerroNative.IsAvailable) { FlushRingIfPending(); FerroNative.DrawPop(_ctx); } }
        protected override void DisposeCore() { }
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
                if (!value)
                    _dispatcher.SignalWakeup();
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
            bool shouldNotifyBridge;
            lock (_queueLock)
            {
                _queue.Add(new QueuedJob(priority.Value, ++_nextSeq, work, ec));
                Monitor.PulseAll(_queueLock);
                shouldNotifyBridge = ReferenceEquals(this, s_ui) && _pumpingThread == null;
            }

            if (shouldNotifyBridge && !CheckAccess())
            {
                if (UiPostBridge != null)
                    UiPostBridge(() => RunJobs());
                else if (FerroNative.IsAvailable)
                    FerroNative.PostToUiThread(() => RunJobs());
            }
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
            var prevPump = _pumpingThread;
            _pumpingThread = Thread.CurrentThread;
            try
            {
                while (frame.Continue)
                {
                    var job = TryDequeueJob(DispatcherPriority.MinValue.Value);
                    if (job != null)
                    {
                        InvokeWithLiveUiCulture(job.Work, job.Context);
                        continue;
                    }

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
            while (!cancellationToken.IsCancellationRequested)
            {
                var job = TryDequeueJob(minPrio);
                if (job == null) break;
                InvokeWithLiveUiCulture(job.Work, job.Context);
            }
            if (FerroNative.IsAvailable && FerroNative.IsUiThread)
            {
                FerroSharedRing.GetOrInit().Flush();
                FerroNative.RunNativeJobs();
            }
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
    public static partial class AssetLoader
    {
        private static Assembly? s_defaultAssembly;

        public static void SetDefaultAssembly(Assembly assembly) => s_defaultAssembly = assembly;

        public static bool Exists(Uri uri, Uri? baseUri = null)
            => TryOpenResource(uri, baseUri, out var s, out _) && DisposeTrue(s);

        public static Stream Open(Uri uri, Uri? baseUri = null)
        {
            if (TryOpenResource(uri, baseUri, out var stream, out _))
                return stream!;
            throw new FileNotFoundException($"Avalonia asset not found: {uri}");
        }

        public static (Stream stream, Assembly assembly) OpenAndGetAssembly(Uri uri, Uri? baseUri = null)
        {
            if (TryOpenResource(uri, baseUri, out var stream, out var asm))
                return (stream!, asm!);
            throw new FileNotFoundException($"Avalonia asset not found: {uri}");
        }

        private static bool DisposeTrue(Stream? s) { s?.Dispose(); return true; }

        private static bool TryOpenResource(Uri uri, Uri? baseUri, out Stream? stream, out Assembly? asm)
        {
            stream = null;
            asm = null;
            var svc = AvaloniaLocator.Current.GetService<IAssetLoader>();
            if (svc != null && svc.Exists(uri, baseUri))
            {
                (stream, asm) = svc.OpenAndGetAssembly(uri, baseUri);
                return stream != null;
            }
            var fullUri = uri.IsAbsoluteUri ? uri : (baseUri != null ? new Uri(baseUri, uri) : uri);
            string? asmName = fullUri.IsAbsoluteUri && fullUri.Scheme == "avares" ? fullUri.Host : s_defaultAssembly?.GetName().Name;
            string relPath = (fullUri.IsAbsoluteUri ? fullUri.AbsolutePath : fullUri.OriginalString).TrimStart('/');

            var candidates = new List<Assembly>();
            if (!string.IsNullOrEmpty(asmName))
            {
                var loaded = AppDomain.CurrentDomain.GetAssemblies().FirstOrDefault(a => string.Equals(a.GetName().Name, asmName, StringComparison.OrdinalIgnoreCase));
                if (loaded != null) candidates.Add(loaded);
            }
            if (s_defaultAssembly != null && !candidates.Contains(s_defaultAssembly)) candidates.Add(s_defaultAssembly);
            foreach (var a in AppDomain.CurrentDomain.GetAssemblies())
                if (!candidates.Contains(a) && !a.IsDynamic) candidates.Add(a);

            string dotted = relPath.Replace('/', '.').Replace('\\', '.');
            foreach (var a in candidates)
            {
                var names = a.GetManifestResourceNames();
                var match = names.FirstOrDefault(n =>
                    string.Equals(n, relPath, StringComparison.OrdinalIgnoreCase)
                    || string.Equals(n, dotted, StringComparison.OrdinalIgnoreCase)
                    || n.EndsWith("." + dotted, StringComparison.OrdinalIgnoreCase)
                    || n.EndsWith("/" + relPath, StringComparison.OrdinalIgnoreCase));
                if (match != null)
                {
                    stream = a.GetManifestResourceStream(match);
                    if (stream != null) { asm = a; return true; }
                }
            }

            // Fallback to filesystem relative to BaseDirectory
            var diskPath = Path.Combine(AppContext.BaseDirectory, relPath);
            if (File.Exists(diskPath))
            {
                stream = File.OpenRead(diskPath);
                asm = s_defaultAssembly ?? Assembly.GetEntryAssembly() ?? typeof(AssetLoader).Assembly;
                return true;
            }
            return false;
        }
    }
}
