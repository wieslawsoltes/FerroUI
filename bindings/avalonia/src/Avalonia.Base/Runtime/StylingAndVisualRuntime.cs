#nullable enable
using System;
using System.Collections;
using System.Collections.Concurrent;
using System.Collections.Generic;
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

    public partial class StyledElement
    {
        private static readonly AvaloniaList<ILogical> s_emptyLogical = new();
        private Classes? _classes;
        private AvaloniaList<ILogical>? _logicalChildren;
        private IResourceDictionary? _resources;
        private Styles? _styles;
        private StyledElement? _parent;
        private AvaloniaObject? _templatedParent;

        public StyledElement() { }

        public Classes Classes => _classes ??= new Classes { Owner = this };
        public string? Name { get => GetValue(NameProperty); set => SetValue(NameProperty, value); }
        public object? DataContext
        {
            get
            {
                if (IsSet(DataContextProperty)) return GetValue(DataContextProperty);
                return _parent?.DataContext;
            }
            set
            {
                var old = DataContext;
                SetValue(DataContextProperty, value);
                if (!Equals(old, value))
                    RaiseDataContextChanged();
            }
        }

        public StyledElement? Parent => _parent;
        ILogical? ILogical.LogicalParent => _parent;
        IAvaloniaReadOnlyList<ILogical> ILogical.LogicalChildren => _logicalChildren ?? s_emptyLogical;
        protected IAvaloniaList<ILogical> LogicalChildren => _logicalChildren ??= new AvaloniaList<ILogical>(2);
        public AvaloniaObject? TemplatedParent { get => _templatedParent; internal set => _templatedParent = value; }
        public IResourceDictionary Resources { get => _resources ??= new ResourceDictionary(); set => _resources = value; }
        public Styles Styles => _styles ??= new Styles();
        public ControlTheme? Theme { get => GetValue(ThemeProperty); set => SetValue(ThemeProperty, value); }
        private ThemeVariant? _localThemeVariant;
        public ThemeVariant ActualThemeVariant => _localThemeVariant ?? _parent?.ActualThemeVariant ?? ThemeVariant.Default;
        internal void SetLocalThemeVariant(ThemeVariant? variant) { _localThemeVariant = variant; RaiseActualThemeVariantChanged(); }

        public event EventHandler? DataContextChanged;
        public event EventHandler? ActualThemeVariantChanged;
        public event EventHandler? Initialized;

        internal void SetLogicalParent(StyledElement? parent)
        {
            if (ReferenceEquals(_parent, parent)) return;
            _parent = parent;
            InheritanceParent = parent;
            if (!IsSet(DataContextProperty) && DataContextChanged != null)
                RaiseDataContextChanged();
        }

        internal void RaiseDataContextChanged()
        {
            DataContextChanged?.Invoke(this, EventArgs.Empty);
            if (_logicalChildren == null) return;
            for (int i = 0; i < _logicalChildren.Count; i++)
            {
                if (_logicalChildren[i] is StyledElement se && !se.IsSet(DataContextProperty))
                    se.RaiseDataContextChanged();
            }
        }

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
            if (_resources != null && _resources.TryGetResource(key, theme ?? ActualThemeVariant, out value))
                return true;
            if (_styles != null && _styles.TryGetResource(key, theme ?? ActualThemeVariant, out value))
                return true;
            if (_parent != null && _parent.TryFindResource(key, theme ?? ActualThemeVariant, out value))
                return true;
            if (FerroAppResourceRegistry.TryGetGlobalResource(key, theme ?? ActualThemeVariant, out value))
                return true;
            value = null;
            return false;
        }

        public bool TryGetResource(object key, ThemeVariant? theme, out object? value)
        {
            if (_resources != null && _resources.TryGetResource(key, theme ?? ActualThemeVariant, out value))
                return true;
            if (_styles != null && _styles.TryGetResource(key, theme ?? ActualThemeVariant, out value))
                return true;
            value = null;
            return false;
        }

        public virtual void BeginInit() { }
        public virtual void EndInit() => Initialized?.Invoke(this, EventArgs.Empty);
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

        protected IAvaloniaList<Visual> VisualChildren => _visualChildren ??= new AvaloniaList<Visual>(2);
        protected Visual? VisualParent => _visualParent;
        protected internal Visual? VisualRoot => _visualRoot;
        public bool IsEffectivelyVisible => IsVisible && (_visualParent == null || _visualParent.IsEffectivelyVisible);

        public event EventHandler<VisualTreeAttachmentEventArgs>? AttachedToVisualTree;
        public event EventHandler<VisualTreeAttachmentEventArgs>? DetachedFromVisualTree;

        public Rect Bounds
        {
            get
            {
                var h = FerroHandle;
                if (h != 0 && FerroNative.IsAvailable)
                {
                    var (x, y, w, hgt) = FerroBackendHost.GetElementBounds(h);
                    if (w > 0 || hgt > 0)
                        return new Rect(x, y, w, hgt);
                }
                return _bounds;
            }
            protected set => _bounds = value;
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
            if (!list.Contains(child))
                list.Add(child);
            var oldParent = child._visualParent;
            child._visualParent = this;
            child.SetLogicalParent(this);
            if (!ReferenceEquals(oldParent, this))
                child.OnVisualParentChanged(oldParent!, this);
            if (_visualRoot != null && !ReferenceEquals(child._visualRoot, _visualRoot))
                child.AttachSubtreeToVisualRoot(_visualRoot, new VisualTreeAttachmentEventArgs(this, _visualRoot));
        }

        internal void DetachVisualChild(Visual child)
        {
            if (child._visualRoot != null)
                child.DetachSubtreeFromVisualRoot(new VisualTreeAttachmentEventArgs(this, child._visualRoot));
            _visualChildren?.Remove(child);
            if (ReferenceEquals(child._visualParent, this))
            {
                child._visualParent = null;
                child.OnVisualParentChanged(this, null!);
            }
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

namespace Avalonia.Layout
{
    public partial class Layoutable
    {
        private Size _desiredSize;
        private bool _isMeasureValid;
        private bool _isArrangeValid;

        public Size DesiredSize
        {
            get
            {
                var h = FerroHandle;
                if (h != 0 && FerroNative.IsAvailable)
                {
                    var (w, hgt) = FerroBackendHost.GetElementDesiredSize(h);
                    if (w > 0 || hgt > 0)
                        return new Size(w, hgt);
                }
                return _desiredSize;
            }
        }

        public bool IsMeasureValid => _isMeasureValid;
        public bool IsArrangeValid => _isArrangeValid;

        public void InvalidateMeasure()
        {
            _isMeasureValid = false;
            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable) FerroNative.InvalidateMeasure(h);
        }

        public void InvalidateArrange()
        {
            _isArrangeValid = false;
            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable) FerroNative.InvalidateArrange(h);
        }

        public void Measure(Size availableSize)
        {
            _desiredSize = MeasureCore(availableSize);
            _isMeasureValid = true;
        }

        public void Arrange(Rect rect)
        {
            ArrangeCore(rect);
            _isArrangeValid = true;
        }

        protected virtual Size MeasureCore(Size availableSize)
        {
            var w = Width;
            var h = Height;
            var mw = double.IsNaN(w) ? availableSize.Width : w;
            var mh = double.IsNaN(h) ? availableSize.Height : h;
            return MeasureOverride(new Size(mw, mh));
        }

        protected virtual Size MeasureOverride(Size availableSize) =>
            new(double.IsNaN(Width) ? 0 : Width, double.IsNaN(Height) ? 0 : Height);

        protected virtual void ArrangeCore(Rect finalRect)
        {
            var finalSize = ArrangeOverride(finalRect.Size);
            Bounds = new Rect(finalRect.Position, finalSize);
        }
        protected virtual Size ArrangeOverride(Size finalSize) => finalSize;
    }
}

namespace Avalonia.Interactivity
{
    public partial class RoutedEvent
    {
        private readonly string _name;
        private readonly RoutingStrategies _routingStrategies;
        private readonly Type _eventArgsType;
        private readonly Type _ownerType;
        internal long FerroEventId { get; }

        public RoutedEvent(string name, RoutingStrategies routingStrategies, Type eventArgsType, Type ownerType)
        {
            _name = name;
            _routingStrategies = name is "Loaded" or "Unloaded" ? RoutingStrategies.Direct : routingStrategies;
            _eventArgsType = eventArgsType;
            _ownerType = ownerType;
            if (FerroIds.EventIdByName.TryGetValue(name, out var eid))
                FerroEventId = eid;
        }

        public string Name => _name;
        public RoutingStrategies RoutingStrategies => _routingStrategies;
        public Type EventArgsType => _eventArgsType;
        public Type OwnerType => _ownerType;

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

    public partial class Interactive
    {
        private Dictionary<RoutedEvent, List<(Delegate Handler, RoutingStrategies Routes, bool HandledToo)>>? _handlers;
        private Dictionary<long, FerroEventSubscription>? _nativeSubs;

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

            // Bridge native FerroUI event dispatch through the single [UnmanagedCallersOnly] FerroDispatcher
            // for plain RoutedEventArgs events. Typed events (e.g. ScrollChangedEventArgs) bind dedicated
            // native callbacks, and Loaded/Unloaded are dispatched deterministically on visual-tree attachment.
            var handle = FerroHandle;
            if (handle != 0
                && routedEvent.FerroEventId > 0
                && routedEvent.EventArgsType == typeof(RoutedEventArgs)
                && routedEvent.Name is not ("Loaded" or "Unloaded")
                && FerroNative.IsAvailable)
            {
                _nativeSubs ??= new Dictionary<long, FerroEventSubscription>(2);
                if (!_nativeSubs.ContainsKey(routedEvent.FerroEventId))
                {
                    var ev = routedEvent;
                    _nativeSubs[ev.FerroEventId] = FerroDispatcher.Subscribe(handle, ev.FerroEventId, (_, _) =>
                    {
                        RaiseEvent(new RoutedEventArgs(ev, this));
                    });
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
            }
        }

        public void RemoveHandler<TEventArgs>(RoutedEvent<TEventArgs> routedEvent, EventHandler<TEventArgs> handler)
            where TEventArgs : RoutedEventArgs
            => RemoveHandler((RoutedEvent)routedEvent, (Delegate)handler);

        public void RaiseEvent(RoutedEventArgs e)
        {
            if (e?.RoutedEvent is null) return;
            e.Source ??= this;
            var routedEvent = e.RoutedEvent;
            // Direct / Bubble walk up the logical tree
            for (StyledElement? cur = this; cur != null; cur = cur.Parent)
            {
                if (cur is Interactive interactive && interactive._handlers != null && interactive._handlers.TryGetValue(routedEvent, out var list))
                {
                    foreach (var entry in list.ToArray())
                    {
                        if (e.Handled && !entry.HandledToo) continue;
                        entry.Handler.DynamicInvoke(interactive, e);
                    }
                }
                if ((routedEvent.RoutingStrategies & RoutingStrategies.Bubble) == 0)
                    break;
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

    public partial class Setter
    {
        public Setter() { }
        public Setter(AvaloniaProperty property, object? value) { Property = property; Value = value; }
        public AvaloniaProperty? Property { get; set; }
        public object? Value { get; set; }
    }

    public partial class Style
    {
        public Style() { }
        public Style(Func<Selector?, Selector> selector) { }
    }

    public partial class ControlTheme
    {
        public ControlTheme() { }
        public ControlTheme(Type targetType) { TargetType = targetType; }
        public Type? TargetType { get; set; }
        public ControlTheme? BasedOn { get; set; }
    }

    public partial class Styles
    {
        private readonly AvaloniaList<IStyle> _items = new();
        private IResourceDictionary? _resources;

        public Styles() { }
        public Styles(IResourceHost? owner) { }

        public int Count => _items.Count;
        public IResourceDictionary Resources { get => _resources ??= new ResourceDictionary(); set => _resources = value; }
        public IStyle this[int index] { get => _items[index]; set => _items[index] = value; }
        public void Add(IStyle item) => _items.Add(item);
        public void AddRange(IEnumerable<IStyle> items) => _items.AddRange(items);
        public void Clear() => _items.Clear();
        public bool Contains(IStyle item) => _items.Contains(item);
        public void CopyTo(IStyle[] array, int arrayIndex) => _items.CopyTo(array, arrayIndex);
        public int IndexOf(IStyle item) => _items.IndexOf(item);
        public void Insert(int index, IStyle item) => _items.Insert(index, item);
        public bool Remove(IStyle item) => _items.Remove(item);
        public void RemoveAt(int index) => _items.RemoveAt(index);
        public AvaloniaList<IStyle>.Enumerator GetEnumerator() => _items.GetEnumerator();
        IEnumerator<IStyle> IEnumerable<IStyle>.GetEnumerator() => _items.GetEnumerator();
        IEnumerator IEnumerable.GetEnumerator() => _items.GetEnumerator();

        public bool TryGetResource(object key, ThemeVariant? theme, out object? value)
        {
            if (_resources != null && _resources.TryGetResource(key, theme, out value))
                return true;
            for (int i = _items.Count - 1; i >= 0; i--)
            {
                if (_items[i] is IResourceNode rn && rn.TryGetResource(key, theme, out value))
                    return true;
            }
            value = null;
            return false;
        }
    }
}

namespace Avalonia.Controls
{
    public partial class ResourceDictionary
    {
        private readonly Dictionary<object, object?> _inner = new();
        private readonly AvaloniaList<IResourceProvider> _merged = new();
        private readonly Dictionary<ThemeVariant, IThemeVariantProvider> _themeDicts = new();

        public ResourceDictionary() { }
        public ResourceDictionary(IResourceHost? owner) { }

        public int Count => _inner.Count;
        public ICollection<object> Keys => _inner.Keys;
        public ICollection<object?> Values => _inner.Values;
        public IList<IResourceProvider> MergedDictionaries => _merged;
        public IDictionary<ThemeVariant, IThemeVariantProvider> ThemeDictionaries => _themeDicts;
        public object? this[object key] { get => _inner.TryGetValue(key, out var v) ? v : null; set => _inner[key] = value; }

        public void Add(object key, object? value) => _inner[key] = value;
        public void Clear() => _inner.Clear();
        public bool ContainsKey(object key) => _inner.ContainsKey(key);
        public bool Remove(object key) => _inner.Remove(key);
        public bool TryGetValue(object key, out object? value) => _inner.TryGetValue(key, out value);
        public IEnumerator<KeyValuePair<object, object?>> GetEnumerator() => _inner.GetEnumerator();
        IEnumerator IEnumerable.GetEnumerator() => _inner.GetEnumerator();

        public override bool TryGetResource(object key, ThemeVariant? theme, out object? value)
        {
            if (theme != null && _themeDicts.TryGetValue(theme, out var tvp) && tvp.TryGetResource(key, theme, out value))
                return true;
            if (theme?.InheritVariant != null && _themeDicts.TryGetValue(theme.InheritVariant, out var itvp) && itvp.TryGetResource(key, theme, out value))
                return true;
            if (_inner.TryGetValue(key, out value))
                return true;
            for (int i = _merged.Count - 1; i >= 0; i--)
            {
                if (_merged[i].TryGetResource(key, theme, out value))
                    return true;
            }
            value = null;
            return false;
        }
    }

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
            private readonly DrawingContext? _context;
            public PushedState(DrawingContext context) { _context = context; }
            public void Dispose() => _context?.PopStateCore();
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
            ctx._ctx = 0;
            s_tlsInstance ??= ctx;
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

        protected override void DrawRectangleCore(IBrush? brush, IPen? pen, RoundedRect rrect, BoxShadows boxShadows = default)
        {
            if (!FerroNative.IsAvailable) return;
            var r = rrect.Rect;
            double rx = rrect.RadiiTopLeft.X;
            double ry = rrect.RadiiTopLeft.Y;
            var ring = FerroSharedRing.GetOrInit();
            if (ring.IsBatching)
            {
                if (rx > 0 || ry > 0)
                    ring.EnqueueDrawRoundedRect(_ctx, r.X, r.Y, r.Width, r.Height, rx, ry, BrushArgb(brush), PenArgb(pen), pen?.Thickness ?? 0);
                else
                    ring.EnqueueDrawRect(_ctx, r.X, r.Y, r.Width, r.Height, BrushArgb(brush), PenArgb(pen), pen?.Thickness ?? 0);
            }
            else
            {
                FerroNative.DrawRect(_ctx, r.X, r.Y, r.Width, r.Height, rx, ry, BrushArgb(brush), PenArgb(pen), pen?.Thickness ?? 0);
            }
        }

        protected override void DrawEllipseCore(IBrush? brush, IPen? pen, Rect rect)
        {
            if (!FerroNative.IsAvailable) return;
            FerroNative.DrawEllipse(_ctx, rect.Center.X, rect.Center.Y, rect.Width * 0.5, rect.Height * 0.5, BrushArgb(brush), PenArgb(pen), pen?.Thickness ?? 0);
        }

        protected override void DrawLineCore(IPen pen, Point p1, Point p2)
        {
            if (!FerroNative.IsAvailable) return;
            FerroNative.DrawLine(_ctx, p1.X, p1.Y, p2.X, p2.Y, PenArgb(pen), pen.Thickness);
        }

        protected override void DrawGeometryCore(IBrush? brush, IPen? pen, Platform.IGeometryImpl geometry) { }
        protected override void DrawGeometryCore(IBrush? brush, IPen? pen, Geometry geometry)
        {
            if (!FerroNative.IsAvailable || geometry is null) return;
            if (geometry is StreamGeometry sg)
            {
                var span = sg.GetUtf8PathSpan();
                if (!span.IsEmpty)
                    FerroNative.DrawPathUtf8(_ctx, span, BrushArgb(brush), PenArgb(pen), pen?.Thickness ?? 0);
                return;
            }
            if (!string.IsNullOrEmpty(geometry.PathData))
                FerroNative.DrawPath(_ctx, geometry.PathData, BrushArgb(brush), PenArgb(pen), pen?.Thickness ?? 0);
        }

        public override void DrawGlyphRun(IBrush? foreground, GlyphRun glyphRun) { }
        public override void Custom(Rendering.SceneGraph.ICustomDrawOperation custom) { }
        protected override void PushOpacityCore(double opacity) { if (FerroNative.IsAvailable) FerroNative.Api->DrawPushOpacity(_ctx, opacity); }
        protected override void PopOpacityCore() { if (FerroNative.IsAvailable) FerroNative.Api->DrawPop(_ctx); }
        protected override void PushClipCore(Rect clip) { if (FerroNative.IsAvailable) FerroNative.Api->DrawPushClip(_ctx, clip.X, clip.Y, clip.Width, clip.Height); }
        protected override void PushClipCore(RoundedRect clip) => PushClipCore(clip.Rect);
        protected override void PopClipCore() { if (FerroNative.IsAvailable) FerroNative.Api->DrawPop(_ctx); }
        protected override void PushGeometryClipCore(Geometry clip) { }
        protected override void PopGeometryClipCore() { }
        protected override void PushOpacityMaskCore(IBrush mask, Rect bounds) { }
        protected override void PopOpacityMaskCore() { }
        protected override void PushTransformCore(Matrix matrix)
        {
            if (FerroNative.IsAvailable)
                FerroNative.Api->DrawPushTransform(_ctx, matrix.M11, matrix.M12, matrix.M21, matrix.M22, matrix.M31, matrix.M32);
        }
        protected override void PopTransformCore() { if (FerroNative.IsAvailable) FerroNative.Api->DrawPop(_ctx); }
        protected override void PushRenderOptionsCore(RenderOptions renderOptions) { }
        protected override void PopRenderOptionsCore() { }
        protected override void PushTextOptionsCore(TextOptions textOptions) { }
        protected override void PopTextOptionsCore() { }
        protected override void PushEffectCore(IEffect effect, Rect clip) { }
        protected override void PopEffectCore() { }
        internal override void PopStateCore() { if (FerroNative.IsAvailable) FerroNative.Api->DrawPop(_ctx); }
        protected override void DisposeCore() { }
    }
}

namespace Avalonia.Threading
{
    public partial class Dispatcher
    {
        private static readonly Dispatcher s_ui = new(Thread.CurrentThread);
        private readonly Thread _thread;

        private Dispatcher(Thread thread) { _thread = thread; }
        static Dispatcher() { UIThread = s_ui; }

        public static Dispatcher CurrentDispatcher => s_ui;
        public Thread Thread => _thread;
        public bool CheckAccess() => !FerroNative.IsAvailable || FerroNative.IsUiThread || Thread.CurrentThread == _thread;
        public void VerifyAccess() { if (!CheckAccess()) throw new InvalidOperationException("Call from invalid thread."); }

        public void Invoke(Action callback)
        {
            if (CheckAccess() || !FerroNative.IsAvailable)
            {
                callback();
                return;
            }
            InvokeAsync(callback).Wait();
        }

        public TResult Invoke<TResult>(Func<TResult> callback)
        {
            if (CheckAccess() || !FerroNative.IsAvailable)
                return callback();
            var op = InvokeAsync(callback);
            op.Wait();
            return op.Result;
        }

        public void Invoke(Action callback, DispatcherPriority priority) => Invoke(callback);

        public DispatcherOperation InvokeAsync(Action callback, DispatcherPriority priority = default)
        {
            if (CheckAccess() || !FerroNative.IsAvailable)
            {
                callback();
                return new DispatcherOperation(this, priority, Task.CompletedTask);
            }
            var tcs = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
            FerroNative.PostToUiThread(() =>
            {
                try { callback(); tcs.TrySetResult(); }
                catch (Exception ex) { tcs.TrySetException(ex); }
            });
            return new DispatcherOperation(this, priority, tcs.Task);
        }

        public DispatcherOperation<TResult> InvokeAsync<TResult>(Func<TResult> callback, DispatcherPriority priority = default)
        {
            if (CheckAccess() || !FerroNative.IsAvailable)
            {
                var res = callback();
                return new DispatcherOperation<TResult>(this, priority, res);
            }
            var tcs = new TaskCompletionSource<TResult>(TaskCreationOptions.RunContinuationsAsynchronously);
            FerroNative.PostToUiThread(() =>
            {
                try { tcs.TrySetResult(callback()); }
                catch (Exception ex) { tcs.TrySetException(ex); }
            });
            return new DispatcherOperation<TResult>(this, priority, tcs.Task);
        }

        public void Post(Action action, DispatcherPriority priority = default)
        {
            if (action is null) return;
            if (CheckAccess() || !FerroNative.IsAvailable)
                action();
            else
                FerroNative.PostToUiThread(action);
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
