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

        internal Classes ClassList => _classes ??= new Classes { Owner = this };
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
                SetDirectStoreValue(NameProperty, value);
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
            return Existing(handle, () => new Styles(this))!;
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
            else if (change.Property.IsClass)
            {
                var name = change.Property.Name["Classes.".Length..];
                if (change.NewValue is true) ClassList.Add(name);
                else ClassList.Remove(name);
            }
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
        private protected override FerroHooks OverriddenMembers()
            => base.OverriddenMembers() | (IsOfApplication((Action<DrawingContext>)Render) ? FerroHooks.Render : 0) | (HearsInApplication ? FerroHooks.Bounds : 0)
            | (IsOfApplication((Action<VisualTreeAttachmentEventArgs>)OnAttachedToVisualTree) || IsOfApplication((Action<VisualTreeAttachmentEventArgs>)OnDetachedFromVisualTree)
                || IsOfApplication((Action<VisualTreeAttachmentEventArgs>)OnAttachedToVisualTreeCore) || IsOfApplication((Action<VisualTreeAttachmentEventArgs>)OnDetachedFromVisualTreeCore) ? FerroHooks.Trees : 0)
            | (IsOfApplication((Action<Visual, Visual>)OnVisualParentChanged) || IsOfApplication((Action)InvalidateMirrorTransform) ? FerroHooks.Places : 0);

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
        internal override bool OverridesMemberFor(AvaloniaProperty property)
            => base.OverridesMemberFor(property) || property == FlowDirectionProperty && IsOfApplication((Action)InvalidateMirrorTransform);

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == FlowDirectionProperty) InvalidateMirrorTransform();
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
        internal bool ReachesAnybody => IsHeard || IsHeardInFerro && _inputKind != NotRouted;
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
            if (e?.RoutedEvent is { ReachesAnybody: false }) return;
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
