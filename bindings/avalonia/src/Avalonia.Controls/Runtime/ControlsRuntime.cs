#nullable enable
using System;
using System.Collections;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.Globalization;
using System.Linq;
using System.Reflection;
using System.Threading.Tasks;
using System.Windows.Input;
using Avalonia.Collections;
using Avalonia.Controls.Documents;
using Avalonia.Controls.Presenters;
using Avalonia.Controls.Primitives;
using Avalonia.Data;
using Avalonia.Interactivity;
using Avalonia.Layout;
using Avalonia.LogicalTree;
using Avalonia.Media;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Controls
{
    public partial class Control
    {
        private bool _isLoaded;

        /// <summary>A container its items control uses again for another item: it stays in the panel.</summary>
        internal bool IsRecycledContainer;

        public bool IsLoaded => _isLoaded;

        protected override void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            if (this is ILogicalScrollable && !OwnAssemblies.Contains(GetType())) RequestHooks(handle, FerroHooks.Scroll);
        }

        /// <summary>This control scrolls itself: FerroUI asks it what it would ask one of its own.</summary>
        internal override long ElementScroll(FerroScrollMember member, Span<double> values, Visual? target)
        {
            if (this is not ILogicalScrollable scrollable) return 0;
            switch (member)
            {
                case FerroScrollMember.Extent: (values[0], values[1]) = (scrollable.Extent.Width, scrollable.Extent.Height); return 1;
                case FerroScrollMember.Viewport: (values[0], values[1]) = (scrollable.Viewport.Width, scrollable.Viewport.Height); return 1;
                case FerroScrollMember.Offset: (values[0], values[1]) = (scrollable.Offset.X, scrollable.Offset.Y); return 1;
                case FerroScrollMember.SetOffset: scrollable.Offset = new Vector(values[0], values[1]); return 1;
                case FerroScrollMember.CanScroll: return (scrollable.CanHorizontallyScroll ? 1 : 0) | (scrollable.CanVerticallyScroll ? 2 : 0);
                case FerroScrollMember.SetCanHorizontally: scrollable.CanHorizontallyScroll = values[0] != 0; return 1;
                case FerroScrollMember.SetCanVertically: scrollable.CanVerticallyScroll = values[0] != 0; return 1;
                case FerroScrollMember.IsEnabled: return scrollable.IsLogicalScrollEnabled ? 1 : 0;
                case FerroScrollMember.ScrollSize: (values[0], values[1]) = (scrollable.ScrollSize.Width, scrollable.ScrollSize.Height); return 1;
                case FerroScrollMember.PageScrollSize: (values[0], values[1]) = (scrollable.PageScrollSize.Width, scrollable.PageScrollSize.Height); return 1;
                case FerroScrollMember.BringIntoView: return target is Control shown && scrollable.BringIntoView(shown, new Rect(values[0], values[1], values[2], values[3])) ? 1 : 0;
                case FerroScrollMember.ControlInDirection: return (long)(scrollable.GetControlInDirection((Avalonia.Input.NavigationDirection)(int)values[0], target as Control)?.EnsureElement() ?? 0);
                case FerroScrollMember.RaiseInvalidated: scrollable.RaiseScrollInvalidated(EventArgs.Empty); return 1;
                case FerroScrollMember.Listen: scrollable.ScrollInvalidated += (_, _) => FerroElementBridge.ScrollInvalidated(FerroHandle); return 1;
                default: return 0;
            }
        }

        /// <summary>What a data template made for this control: in its template of FerroUI it is shown in a part .NET does not see.</summary>
        internal void AdoptSlotChild(Control child)
        {
            if (child.Parent == null) AdoptLogicalChild(child);
            if (child.VisualParent == null) using (new AdoptionScope()) VisualChildren.Add(child);
        }

        internal void ReleaseSlotChild(Control child)
        {
            ReleaseLogicalChild(child);
            if (child.VisualParent == this) using (new AdoptionScope()) VisualChildren.Remove(child);
        }

        internal void SetPseudoClass(string name, bool active)
        {
            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable)
                FerroNative.SetPseudoClass(h, name, active);
        }

        internal void MarkLoaded()
        {
            if (_isLoaded) return;
            _isLoaded = true;
            RaiseEvent(new RoutedEventArgs(LoadedEvent, this));
        }

        internal override void NotifyVisualTreeAttached()
        {
            MarkLoaded();
        }

        internal override void NotifyVisualTreeDetached()
        {
            if (_isLoaded)
            {
                _isLoaded = false;
                RaiseEvent(new RoutedEventArgs(UnloadedEvent, this));
            }
        }

        /// <summary><see cref="SizeChanged"/> follows the bounds, which FerroUI tells an object somebody asked for.</summary>
        private void OnBoundsChanged(AvaloniaPropertyChangedEventArgs change)
        {
            var (before, after) = (((Rect)change.OldValue!).Size, ((Rect)change.NewValue!).Size);
            if (before == after) return;
            var args = new SizeChangedEventArgs(SizeChangedEvent, this, before, after);
            OnSizeChanged(args);
            RaiseEvent(args);
        }

        private protected override void OnHandlerAdded(RoutedEvent routedEvent)
        {
            base.OnHandlerAdded(routedEvent);
            if (routedEvent == SizeChangedEvent) OnBoundsRequested();
        }
    }

    public partial class Decorator
    {
        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == ChildProperty)
            {
                if (change.OldValue is Control oldC)
                {
                    ReleaseLogicalChild(oldC);
                    DetachVisualChild(oldC);
                }
                if (change.NewValue is Control newC)
                {
                    AdoptLogicalChild(newC);
                    AttachVisualChild(newC);
                    SyncChildToNative(newC);
                }
                else
                {
                    ClearNativeChild();
                }
            }
        }

        private void SyncChildToNative(Control child)
        {
            var ph = FerroHandle;
            var ch = child.FerroHandle;
            if (ph == 0 || ch == 0 || !FerroNative.IsAvailable) return;
            if (FerroSharedRing.ActiveBatchRing is { } ring) ring.EnqueueSetHandle(ph, FerroIds.Properties.Child, ch);
            else FerroNative.SetHandle(ph, FerroIds.Properties.Child, ch);
        }

        private void ClearNativeChild()
        {
            var ph = FerroHandle;
            if (ph == 0 || !FerroNative.IsAvailable) return;
            if (FerroSharedRing.ActiveBatchRing is { } ring) ring.EnqueueClear(ph, FerroIds.Properties.Child);
            else FerroNative.Clear(ph, FerroIds.Properties.Child);
        }
    }

    public partial class Border
    {
    }

    public partial class Viewbox
    {
        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == ChildProperty)
            {
                if (change.OldValue is Control oldC)
                {
                    ReleaseLogicalChild(oldC);
                    DetachVisualChild(oldC);
                }
                if (change.NewValue is Control newC)
                {
                    AdoptLogicalChild(newC);
                    AttachVisualChild(newC);
                    var ph = FerroHandle;
                    var ch = newC.FerroHandle;
                    if (ph != 0 && ch != 0 && FerroNative.IsAvailable)
                        FerroNative.SetHandle(ph, FerroIds.Properties.Child, ch);
                }
                else
                {
                    var ph = FerroHandle;
                    if (ph != 0 && FerroNative.IsAvailable)
                        FerroNative.Clear(ph, FerroIds.Properties.Child);
                }
            }
        }
    }

    /// <summary>
    /// A content or a header that is data, in a control with a template of FerroUI: a data template of .NET makes
    /// the control that shows it, and FerroUI is given that. (A presenter in a template of .NET builds it itself.)
    /// </summary>
    internal sealed class ContentSlot
    {
        private Control? _built;
        private object? _content;
        private Templates.IDataTemplate? _template;

        public static void Update(ref ContentSlot? slot, Control owner, AvaloniaProperty property, long id, object? content, Templates.IDataTemplate? template, bool hasTemplateOfFerro)
        {
            bool data = hasTemplateOfFerro && content != null && (template != null || content is not (string or Control));
            if (!data && slot == null) return;
            (slot ??= new ContentSlot()).Update(owner, property, id, content, template, data);
        }

        private void Update(Control owner, AvaloniaProperty property, long id, object? content, Templates.IDataTemplate? template, bool data)
        {
            var h = owner.FerroHandle;
            if (h == 0 || !FerroNative.IsAvailable) return;
            if (_built != null && data && ReferenceEquals(content, _content) && ReferenceEquals(template, _template)) return;
            if (data && template == null && !((ILogical)owner).IsAttachedToLogicalTree) return;
            (_content, _template) = (content, template);
            var before = _built;
            _built = data ? ContentPresenter.Build(owner, content, template) : null;
            if (before != null && !ReferenceEquals(before, content)) owner.ReleaseSlotChild(before);
            if (_built == null)
            {
                if (before != null) property.SyncTo(owner, content);
                return;
            }
            owner.AdoptSlotChild(_built);
            FerroNative.SetHandle(h, id, _built.EnsureElement());
        }
    }

    public partial class ContentControl
    {
        private ContentPresenter? _presenter;
        private bool _isAdoptingContent;

        public ContentPresenter? Presenter => _presenter ?? OwnPresenter();

        /// <summary>The presenter in a template of FerroUI, as a window has one.</summary>
        private unsafe ContentPresenter? OwnPresenter()
        {
            if (Template is not null || FerroHandle is not (not 0 and var handle) || !FerroNative.IsAvailable) return null;
            ulong part;
            fixed (byte* name = "PART_ContentPresenter"u8) part = FerroImports.Part(handle, name, "PART_ContentPresenter"u8.Length);
            _presenter = Existing<ContentPresenter>(part, static () => new ContentPresenter());
            _presenter?.Presents(this);
            return _presenter;
        }

        /// <summary>FerroUI gives the control its content: what .NET shows of it follows.</summary>
        internal void WatchContent()
        {
            if (FerroHandle is not (not 0 and var handle) || !FerroNative.IsAvailable) return;
            FerroImports.WatchContent(EnsureElement(handle));
            OnMade(2);
        }

        internal override void OnMade(int what)
        {
            base.OnMade(what);
            if (what != 2) return;
            _isAdoptingContent = IsSyncSuspended = true;
            try { SetCurrentValue(ContentProperty, FerroNative.GetString(FerroHandle, ContentProperty.FerroPropertyId)); }
            finally { _isAdoptingContent = IsSyncSuspended = false; }
        }

        protected virtual bool RegisterContentPresenter(ContentPresenter presenter)
        {
            if (presenter != null && presenter.Name == "PART_ContentPresenter")
            {
                _presenter = presenter;
                return true;
            }
            return false;
        }

        private protected override void OnOwnTemplateApplied(TemplateAppliedEventArgs e)
        {
            base.OnOwnTemplateApplied(e);
            if (e.NameScope.Find<ContentPresenter>("PART_ContentPresenter") is { } cp)
            {
                RegisterContentPresenter(cp);
            }
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (_isAdoptingContent) return;
            if (change.Property == ContentProperty)
            {
                if (change.OldValue is Control oldC)
                {
                    ReleaseLogicalChild(oldC);
                    if (oldC.VisualParent == this) DetachFromVisualTree(oldC);
                }
                if (change.NewValue is Control newC)
                {
                    AdoptLogicalChild(newC);
                    if (Template == null) AttachVisualChild(newC);
                }
                BuildContent();
            }
            else if (change.Property == ContentTemplateProperty)
            {
                BuildContent();
            }
            else if (change.Property == TemplateProperty)
            {
                if (Content is Control content)
                {
                    if (Template != null && content.VisualParent == this) DetachFromVisualTree(content);
                    else if (Template == null && content.VisualParent == null) AttachVisualChild(content);
                }
                BuildContent();
            }
        }

        private void DetachFromVisualTree(Control child)
        {
            using (new AdoptionScope()) VisualChildren.Remove(child);
        }

        private ContentSlot? _contentSlot;

        private void BuildContent() => ContentSlot.Update(ref _contentSlot, this, ContentProperty, FerroIds.Properties.Content, Content, ContentTemplate, Template == null);

        private protected override void OnOwnAttachedToLogicalTree()
        {
            base.OnOwnAttachedToLogicalTree();
            // The data templates are those of the ancestors.
            BuildContent();
        }
    }

    public partial class Controls
    {
        public Controls() => ResetBehavior = ResetBehavior.Remove;
        public Controls(IEnumerable<Control> items) : base(items) => ResetBehavior = ResetBehavior.Remove;
    }

    public partial class Panel
    {
        private readonly Controls _children;
        private List<Control>? _attachedSnapshot;

        public Panel()
        {
            _children = new Controls();
            _children.CollectionChanged += OnChildrenChanged;
        }

        [global::Avalonia.Metadata.Content]
        public Controls Children => _children;

        internal static void NativeAttachChild(ulong parentHandle, Control c, int insertIndex, FerroSharedRing? ring, bool useRing)
        {
            var ch = c.FerroHandle;
            if (parentHandle == 0 || ch == 0 || !FerroNative.IsAvailable) return;
            var oldParent = c.NativePanelParentHandle;
            if (oldParent != 0 && oldParent != parentHandle)
            {
                if (useRing) ring!.EnqueueRemoveChild(oldParent, ch);
                else FerroNative.RemoveChild(oldParent, ch);
                c.NativePanelParentHandle = 0;
            }
            if (c.NativePanelParentHandle == parentHandle) return;
            if (insertIndex < 0)
            {
                if (useRing) ring!.EnqueueAddChild(parentHandle, ch);
                else FerroNative.AddChild(parentHandle, ch);
            }
            else
            {
                if (useRing) ring!.EnqueuePanelInsertChild(parentHandle, insertIndex, ch);
                else FerroNative.PanelInsertChild(parentHandle, insertIndex, ch);
            }
            c.NativePanelParentHandle = parentHandle;
        }

        internal static void NativeDetachChild(ulong parentHandle, Control c, FerroSharedRing? ring, bool useRing)
        {
            var ch = c.FerroHandle;
            if (parentHandle == 0 || ch == 0 || !FerroNative.IsAvailable) return;
            if (c.NativePanelParentHandle != parentHandle) return;
            if (useRing) ring!.EnqueueRemoveChild(parentHandle, ch);
            else FerroNative.RemoveChild(parentHandle, ch);
            c.NativePanelParentHandle = 0;
        }

        private bool _adoptingContainers;

        protected static void AffectsParentArrange<TPanel>(params AvaloniaProperty[] properties) where TPanel : Panel
            => AffectsParent<TPanel>(properties, static panel => panel.InvalidateArrange());

        protected static void AffectsParentMeasure<TPanel>(params AvaloniaProperty[] properties) where TPanel : Panel
            => AffectsParent<TPanel>(properties, static panel => panel.InvalidateMeasure());

        private static void AffectsParent<TPanel>(AvaloniaProperty[] properties, Action<Panel> invalidate) where TPanel : Panel
        {
            var observer = new Avalonia.Reactive.AnonymousObserver<AvaloniaPropertyChangedEventArgs>(e => { if ((e.Sender as Control)?.VisualParent is TPanel panel) invalidate(panel); });
            foreach (var property in properties) property.Changed.Subscribe(observer);
        }

        /// <summary>FerroUI has put a container of an items control into this panel.</summary>
        internal void AdoptContainer(Control container, int index)
        {
            if (ReferenceEquals(container.VisualParent, this)) return;
            // A virtualizing panel keeps its containers in no order.
            ChangeContainers(this is VirtualizingPanel || index >= _children.Count ? _children.Count : index, container);
        }

        internal void ReleaseContainer(Control container)
        {
            int index = _children.IndexOf(container);
            if (index >= 0) ChangeContainers(index, null);
        }

        private void ChangeContainers(int index, Control? added)
        {
            _adoptingContainers = true;
            try
            {
                using (new AdoptionScope())
                {
                    if (added == null)
                    {
                        VisualChildren.Remove(_children[index]);
                        _children.RemoveAt(index);
                    }
                    else
                    {
                        _children.Insert(index, added);
                        VisualChildren.Insert(Math.Min(index, VisualChildren.Count), added);
                    }
                }
            }
            finally { _adoptingContainers = false; }
        }

        private bool _isFilled;

        /// <summary>FerroUI fills the panel: what it puts there gets an object, for its styles and for who walks the tree.</summary>
        internal void WatchFilling()
        {
            if (_isFilled || FerroHandle is not (not 0 and var handle) || !FerroNative.IsAvailable) return;
            _isFilled = true;
            FerroImports.WatchChildren(EnsureElement(handle));
            OnMade(0);
        }

        internal override unsafe void OnMade(int what)
        {
            base.OnMade(what);
            if (what != 0 || _adoptingContainers) return;
            var handle = FerroHandle;
            int count = FerroImports.MadeChildren(handle, null, null, 0);
            var (handles, classes) = (new ulong[count], new int[count]);
            fixed (ulong* h = handles)
            fixed (int* c = classes) FerroImports.MadeChildren(handle, h, c, count);
            foreach (var gone in _children.Where(child => !handles.Contains(child.FerroHandle)).ToArray())
            {
                ReleaseContainer(gone);
                ReleaseLogicalChild(gone);
            }
            for (int i = 0; i < count; i++)
            {
                var child = Existing<Control>(handles[i], classes[i] switch { 1 => static () => new Primitives.CalendarDayButton(), 2 => static () => new Primitives.CalendarButton(), 3 => static () => new ListBoxItem(), _ => static () => new Control() },
                    hasLook: classes[i] == 0)!;
                if (child.VisualParent != null) continue;
                child.NativePanelParentHandle = handle;
                if (classes[i] != 0)
                {
                    child.AdoptClasses();
                    (child as ContentControl)?.WatchContent();
                }
                // The styles look at the logical parent.
                AdoptLogicalChild(child);
                AdoptContainer(child, i);
            }
            OnFilled();
        }

        /// <summary>The children FerroUI made are there.</summary>
        private protected virtual void OnFilled() { }

        /// <summary>FerroUI has moved containers: they get the order of their items.</summary>
        internal void SortContainers(ItemsControl owner)
        {
            var sorted = _children.OrderBy(owner.IndexFromContainer).ToList();
            _adoptingContainers = true;
            try
            {
                for (int i = 0; i < sorted.Count; i++)
                    if (!ReferenceEquals(_children[i], sorted[i])) _children.Move(_children.IndexOf(sorted[i]), i);
            }
            finally { _adoptingContainers = false; }
        }

        private void OnChildrenChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            if (_adoptingContainers) return;
            var ph = FerroHandle;
            var ring = FerroSharedRing.ActiveBatchRing;
            bool useRing = ring != null;

            void Detach(Control child, int at)
            {
                if (_attachedSnapshot is { } known)
                {
                    if ((uint)at < (uint)known.Count && ReferenceEquals(known[at], child)) known.RemoveAt(at);
                    else known.Remove(child);
                }
                ReleaseLogicalChild(child, at);
                DetachVisualChild(child, at);
                NativeDetachChild(ph, child, ring, useRing);
            }

            switch (e.Action)
            {
                case NotifyCollectionChangedAction.Reset:
                {
                    if (_attachedSnapshot != null)
                    {
                        for (int i = 0; i < _attachedSnapshot.Count; i++)
                        {
                            var old = _attachedSnapshot[i];
                            ReleaseLogicalChild(old);
                            DetachVisualChild(old);
                            if (old.NativePanelParentHandle == ph)
                                old.NativePanelParentHandle = 0;
                        }
                        _attachedSnapshot.Clear();
                    }
                    if (ph != 0 && FerroNative.IsAvailable)
                    {
                        if (useRing) ring!.EnqueuePanelClear(ph);
                        else FerroNative.PanelClear(ph);
                    }
                    if (_children.Count > 0)
                    {
                        _attachedSnapshot ??= new List<Control>(_children.Count);
                        for (int i = 0; i < _children.Count; i++)
                        {
                            var c = _children[i];
                            _attachedSnapshot.Add(c);
                            AdoptLogicalChild(c);
                            AttachVisualChild(c);
                            NativeAttachChild(ph, c, -1, ring, useRing);
                        }
                    }
                    return;
                }

                case NotifyCollectionChangedAction.Move:
                {
                    if (_attachedSnapshot != null && e.OldStartingIndex >= 0 && e.OldStartingIndex < _attachedSnapshot.Count)
                    {
                        var moved = _attachedSnapshot[e.OldStartingIndex];
                        _attachedSnapshot.RemoveAt(e.OldStartingIndex);
                        int dst = Math.Clamp(e.NewStartingIndex, 0, _attachedSnapshot.Count);
                        _attachedSnapshot.Insert(dst, moved);
                    }
                    if (ph != 0 && FerroNative.IsAvailable && e.OldStartingIndex >= 0 && e.NewStartingIndex >= 0)
                    {
                        if (useRing) ring!.EnqueuePanelMoveChild(ph, e.OldStartingIndex, e.NewStartingIndex);
                        else FerroNative.PanelMoveChild(ph, e.OldStartingIndex, e.NewStartingIndex);
                    }
                    return;
                }

                case NotifyCollectionChangedAction.Add:
                {
                    if (e.NewItems == null) return;
                    _attachedSnapshot ??= new List<Control>(_children.Count);
                    int baseIdx = e.NewStartingIndex;
                    bool isAppend = baseIdx < 0 || baseIdx >= _children.Count - e.NewItems.Count;
                    for (int i = 0; i < e.NewItems.Count; i++)
                    {
                        if (e.NewItems[i] is not Control c) continue;
                        int idx = isAppend ? _attachedSnapshot.Count : Math.Clamp(baseIdx + i, 0, _attachedSnapshot.Count);
                        _attachedSnapshot.Insert(idx, c);
                        AdoptLogicalChild(c);
                        AttachVisualChild(c);
                        NativeAttachChild(ph, c, isAppend ? -1 : baseIdx + i, ring, useRing);
                    }
                    return;
                }

                case NotifyCollectionChangedAction.Remove:
                {
                    if (e.OldItems == null) return;
                    // Each one is where the list had it, as those before it are gone already.
                    foreach (var obj in e.OldItems)
                        if (obj is Control c) Detach(c, e.OldStartingIndex);
                    return;
                }

                case NotifyCollectionChangedAction.Replace:
                {
                    if (e.OldItems != null)
                    {
                        foreach (var obj in e.OldItems)
                            if (obj is Control c) Detach(c, e.OldStartingIndex);
                    }
                    if (e.NewItems != null)
                    {
                        _attachedSnapshot ??= new List<Control>(_children.Count);
                        int baseIdx = Math.Max(0, e.NewStartingIndex);
                        for (int i = 0; i < e.NewItems.Count; i++)
                        {
                            if (e.NewItems[i] is not Control c) continue;
                            int idx = Math.Clamp(baseIdx + i, 0, _attachedSnapshot.Count);
                            _attachedSnapshot.Insert(idx, c);
                            AdoptLogicalChild(c);
                            AttachVisualChild(c);
                            NativeAttachChild(ph, c, baseIdx + i, ring, useRing);
                        }
                    }
                    return;
                }
            }
        }
    }

    public readonly partial struct GridLength
    {
        private readonly double _value;
        private readonly GridUnitType _type;

        public GridLength(double value) : this(value, GridUnitType.Pixel) { }
        public GridLength(double value, GridUnitType type) { _value = value; _type = type; }

        public static GridLength Auto => new(0, GridUnitType.Auto);
        public static GridLength Star => new(1, GridUnitType.Star);
        public double Value => _value;
        public GridUnitType GridUnitType => _type;
        public bool IsAbsolute => _type == GridUnitType.Pixel;
        public bool IsAuto => _type == GridUnitType.Auto;
        public bool IsStar => _type == GridUnitType.Star;

        public static GridLength Parse(string s)
        {
            s = s.Trim();
            if (s.Equals("Auto", StringComparison.OrdinalIgnoreCase)) return Auto;
            if (s == "*") return Star;
            if (s.EndsWith('*')) return new(double.Parse(s[..^1], CultureInfo.InvariantCulture), GridUnitType.Star);
            return new(double.Parse(s, CultureInfo.InvariantCulture), GridUnitType.Pixel);
        }

        public static IEnumerable<GridLength> ParseLengths(string s)
        {
            if (string.IsNullOrWhiteSpace(s)) return Array.Empty<GridLength>();
            var seps = s.Contains(',') ? new[] { ',' } : new[] { ' ', '\t', '\r', '\n' };
            return s.Split(seps, StringSplitOptions.RemoveEmptyEntries).Select(Parse);
        }

        public bool Equals(GridLength other) => _value.Equals(other._value) && _type == other._type;
        public override bool Equals(object? obj) => obj is GridLength gl && Equals(gl);
        public override int GetHashCode() => HashCode.Combine(_value, _type);
        public override string ToString() => _type switch
        {
            GridUnitType.Auto => "Auto",
            GridUnitType.Star => _value.ToString(CultureInfo.InvariantCulture) + "*",
            _ => _value.ToString(CultureInfo.InvariantCulture),
        };
        public static bool operator ==(GridLength a, GridLength b) => a.Equals(b);
        public static bool operator !=(GridLength a, GridLength b) => !a.Equals(b);
    }

    public partial class ColumnDefinition
    {
        public ColumnDefinition() { }
        public ColumnDefinition(double value, GridUnitType type) { Width = new GridLength(value, type); }
        public ColumnDefinition(GridLength width) { Width = width; }
    }

    public partial class RowDefinition
    {
        public RowDefinition() { }
        public RowDefinition(double value, GridUnitType type) { Height = new GridLength(value, type); }
        public RowDefinition(GridLength height) { Height = height; }
    }

    public partial class ColumnDefinitions
    {
        public ColumnDefinitions() => ResetBehavior = ResetBehavior.Remove;
        public ColumnDefinitions(string s) : this() { AddRange(GridLength.ParseLengths(s).Select(gl => new ColumnDefinition(gl))); }
        public static ColumnDefinitions Parse(string s) => new(s);
        public override string ToString() => string.Join(",", this.Select(c => c.Width.ToString()));
    }

    public partial class RowDefinitions
    {
        public RowDefinitions() => ResetBehavior = ResetBehavior.Remove;
        public RowDefinitions(string s) : this() { AddRange(GridLength.ParseLengths(s).Select(gl => new RowDefinition(gl))); }
        public static RowDefinitions Parse(string s) => new(s);
        public override string ToString() => string.Join(",", this.Select(r => r.Height.ToString()));
    }

    public partial class Grid
    {
        private ColumnDefinitions? _columns;
        private RowDefinitions? _rows;

        public ColumnDefinitions ColumnDefinitions
        {
            get
            {
                if (_columns is null) Have(ref _columns, new ColumnDefinitions());
                return _columns!;
            }
            set
            {
                if (Have(ref _columns, value)) SendDefinitions(value);
            }
        }

        public RowDefinitions RowDefinitions
        {
            get
            {
                if (_rows is null) Have(ref _rows, new RowDefinitions());
                return _rows!;
            }
            set
            {
                if (Have(ref _rows, value)) SendDefinitions(value);
            }
        }

        private bool Have<T>(ref T? current, T? value) where T : class, INotifyCollectionChanged, System.Collections.IList
        {
            if (ReferenceEquals(current, value)) return false;
            if (current != null)
            {
                current.CollectionChanged -= OnDefinitionsChanged;
                foreach (DefinitionBase definition in current) definition.Owner = null;
            }
            current = value;
            if (value is null) return false;
            value.CollectionChanged += OnDefinitionsChanged;
            foreach (DefinitionBase definition in value) definition.Owner = this;
            return true;
        }

        private void OnDefinitionsChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            foreach (DefinitionBase definition in e.OldItems ?? Array.Empty<DefinitionBase>()) definition.Owner = null;
            foreach (DefinitionBase definition in e.NewItems ?? Array.Empty<DefinitionBase>()) definition.Owner = this;
            SendDefinitions((System.Collections.IList)sender!);
        }

        private System.Collections.IList? ListOf(DefinitionBase definition) => definition is RowDefinition ? _rows : _columns;

        private unsafe void SendDefinitions(System.Collections.IList definitions)
        {
            var handle = FerroHandle;
            if (handle == 0 || !FerroNative.IsAvailable) return;
            Span<FerroGridDefinition> values = definitions.Count <= 32 ? stackalloc FerroGridDefinition[definitions.Count] : new FerroGridDefinition[definitions.Count];
            for (int i = 0; i < values.Length; i++) values[i] = ((DefinitionBase)definitions[i]!).Value;
            fixed (FerroGridDefinition* first = values) FerroImports.GridDefinitions(handle, definitions is RowDefinitions, first, values.Length);
            foreach (DefinitionBase definition in definitions)
                if (definition.SharedSizeGroup is { Length: > 0 }) SendGroup(definition);
        }

        /// <summary>A column or a row has another size, limit or group.</summary>
        internal unsafe void SendDefinition(DefinitionBase definition, bool isGroup)
        {
            var handle = FerroHandle;
            if (handle == 0 || !FerroNative.IsAvailable) return;
            var value = definition.Value;
            if (isGroup) SendGroup(definition);
            else FerroImports.GridDefinition(handle, definition is RowDefinition, ListOf(definition)!.IndexOf(definition), &value);
        }

        private unsafe void SendGroup(DefinitionBase definition)
        {
            var group = definition.SharedSizeGroup ?? "";
            fixed (char* text = group) FerroImports.GridGroup(FerroHandle, definition is RowDefinition, ListOf(definition)!.IndexOf(definition), text, group.Length);
        }

        internal unsafe FerroGridDefinition ReadDefinition(DefinitionBase definition)
        {
            FerroGridDefinition value = default;
            if (FerroHandle is not 0 and var handle && FerroNative.IsAvailable) FerroImports.GridRead(handle, definition is RowDefinition, ListOf(definition)!.IndexOf(definition), &value);
            return value;
        }

        /// <summary>A splitter has changed the sizes.</summary>
        internal void ReadDefinitions()
        {
            foreach (DefinitionBase definition in ((IEnumerable<DefinitionBase>?)_columns ?? []).Concat((IEnumerable<DefinitionBase>?)_rows ?? [])) definition.Read(ReadDefinition(definition));
        }

        public static int GetColumn(Control element) => element.GetValue(ColumnProperty);
        public static void SetColumn(Control element, int value) => element.SetValue(ColumnProperty, value);
        public static int GetRow(Control element) => element.GetValue(RowProperty);
        public static void SetRow(Control element, int value) => element.SetValue(RowProperty, value);
        public static int GetColumnSpan(Control element) => element.GetValue(ColumnSpanProperty);
        public static void SetColumnSpan(Control element, int value) => element.SetValue(ColumnSpanProperty, value);
        public static int GetRowSpan(Control element) => element.GetValue(RowSpanProperty);
        public static void SetRowSpan(Control element, int value) => element.SetValue(RowSpanProperty, value);
    }

    public partial class DockPanel
    {
        static DockPanel()
        {
            DockProperty.Changed.AddClassHandler<Control>(static (c, _) =>
            {
                if (c.VisualParent is DockPanel dp) dp.InvalidateMeasure();
                else if (c.Parent is DockPanel dp2) dp2.InvalidateMeasure();
            });
        }

        public static Dock GetDock(Control control) => control.GetValue(DockProperty);
        public static void SetDock(Control control, Dock value) => control.SetValue(DockProperty, value);
    }

    public partial class Canvas
    {
        public static double GetLeft(AvaloniaObject element) => element.GetValue(LeftProperty);
        public static void SetLeft(AvaloniaObject element, double value) => element.SetValue(LeftProperty, value);
        public static double GetTop(AvaloniaObject element) => element.GetValue(TopProperty);
        public static void SetTop(AvaloniaObject element, double value) => element.SetValue(TopProperty, value);
        public static double GetRight(AvaloniaObject element) => element.GetValue(RightProperty);
        public static void SetRight(AvaloniaObject element, double value) => element.SetValue(RightProperty, value);
        public static double GetBottom(AvaloniaObject element) => element.GetValue(BottomProperty);
        public static void SetBottom(AvaloniaObject element, double value) => element.SetValue(BottomProperty, value);
    }

    public partial class Button
    {
        internal void PerformClick() => OnClick();
    }

    public partial class ScrollChangedEventArgs
    {
        public ScrollChangedEventArgs(Vector extentDelta, Vector offsetDelta, Vector viewportDelta)
            : base(ScrollViewer.ScrollChangedEvent)
        {
            ExtentDelta = extentDelta;
            OffsetDelta = offsetDelta;
            ViewportDelta = viewportDelta;
        }

        public ScrollChangedEventArgs(RoutedEvent routedEvent, Vector extentDelta, Vector offsetDelta, Vector viewportDelta)
            : base(routedEvent)
        {
            ExtentDelta = extentDelta;
            OffsetDelta = offsetDelta;
            ViewportDelta = viewportDelta;
        }

        public Vector ExtentDelta { get; }
        public Vector OffsetDelta { get; }
        public Vector ViewportDelta { get; }
    }

    public partial class ScrollViewer
    {
        private bool _nativeScrollHooked;
        private bool _readingScroll;
        private Size _extent;
        private Size _viewport;

        protected override void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            if (handle != 0 && FerroNative.IsAvailable && !_nativeScrollHooked)
            {
                _nativeScrollHooked = true;
                FerroNative.ScrollOnChanged(handle, OnNativeScrollChanged);
            }
        }

        /// <summary>FerroUI scrolls, and limits the offset to the extent: this reads what it has.</summary>
        private void ReadScroll()
        {
            Span<double> values = stackalloc double[6];
            if (_readingScroll || !FerroElementBridge.ScrollInfo(FerroHandle, values)) return;
            _readingScroll = true;
            try
            {
                var (oldExtent, oldViewport) = (_extent, _viewport);
                _extent = new Size(values[2], values[3]);
                _viewport = new Size(values[4], values[5]);
                if (oldExtent != _extent) RaisePropertyChanged(ExtentProperty, oldExtent, _extent);
                if (oldViewport != _viewport) RaisePropertyChanged(ViewportProperty, oldViewport, _viewport);
                var offset = new Vector(values[0], values[1]);
                if (Offset != offset) SetCurrentValue(OffsetProperty, offset);
            }
            finally
            {
                _readingScroll = false;
            }
        }

        private void OnNativeScrollChanged(double dx, double dy, double dex, double dey, double dvx, double dvy)
        {
            ReadScroll();
            var args = new ScrollChangedEventArgs(ScrollChangedEvent, new Vector(dex, dey), new Vector(dx, dy), new Vector(dvx, dvy));
            OnScrollChanged(args);
            RaiseEvent(args);
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == OffsetProperty) ReadScroll();
        }

        public void ScrollToEnd()
        {
            var h = FerroHandle;
            if (h == 0 || !FerroNative.IsAvailable) return;
            FerroNative.ScrollToEnd(h);
            ReadScroll();
        }

        public void ScrollToHome() => Offset = default;

        public Size Extent
        {
            get
            {
                Span<double> values = stackalloc double[6];
                return FerroElementBridge.ScrollInfo(FerroHandle, values) ? new Size(values[2], values[3]) : _extent;
            }
        }

        public Size Viewport
        {
            get
            {
                Span<double> values = stackalloc double[6];
                return FerroElementBridge.ScrollInfo(FerroHandle, values) ? new Size(values[4], values[5]) : _viewport;
            }
        }

        protected bool CanHorizontallyScroll => HorizontalScrollBarVisibility != ScrollBarVisibility.Disabled;
        protected bool CanVerticallyScroll => VerticalScrollBarVisibility != ScrollBarVisibility.Disabled;
        bool IScrollable.CanHorizontallyScroll => CanHorizontallyScroll;
        bool IScrollable.CanVerticallyScroll => CanVerticallyScroll;

        public static bool GetAllowAutoHide(Control control) => control.GetValue(AllowAutoHideProperty);
        public static void SetAllowAutoHide(Control control, bool value) => control.SetValue(AllowAutoHideProperty, value);
        public static bool GetBringIntoViewOnFocusChange(Control control) => control.GetValue(BringIntoViewOnFocusChangeProperty);
        public static void SetBringIntoViewOnFocusChange(Control control, bool value) => control.SetValue(BringIntoViewOnFocusChangeProperty, value);
        public static ScrollBarVisibility GetHorizontalScrollBarVisibility(Control control) => control.GetValue(HorizontalScrollBarVisibilityProperty);
        public static void SetHorizontalScrollBarVisibility(Control control, ScrollBarVisibility value) => control.SetValue(HorizontalScrollBarVisibilityProperty, value);
        public static SnapPointsAlignment GetHorizontalSnapPointsAlignment(Control control) => control.GetValue(HorizontalSnapPointsAlignmentProperty);
        public static void SetHorizontalSnapPointsAlignment(Control control, SnapPointsAlignment value) => control.SetValue(HorizontalSnapPointsAlignmentProperty, value);
        public static SnapPointsType GetHorizontalSnapPointsType(Control control) => control.GetValue(HorizontalSnapPointsTypeProperty);
        public static void SetHorizontalSnapPointsType(Control control, SnapPointsType value) => control.SetValue(HorizontalSnapPointsTypeProperty, value);
        public static bool GetIsDeferredScrollingEnabled(Control control) => control.GetValue(IsDeferredScrollingEnabledProperty);
        public static void SetIsDeferredScrollingEnabled(Control control, bool value) => control.SetValue(IsDeferredScrollingEnabledProperty, value);
        public static bool GetIsScrollChainingEnabled(Control control) => control.GetValue(IsScrollChainingEnabledProperty);
        public static void SetIsScrollChainingEnabled(Control control, bool value) => control.SetValue(IsScrollChainingEnabledProperty, value);
        public static bool GetIsScrollInertiaEnabled(Control control) => control.GetValue(IsScrollInertiaEnabledProperty);
        public static void SetIsScrollInertiaEnabled(Control control, bool value) => control.SetValue(IsScrollInertiaEnabledProperty, value);
        public static ScrollBarVisibility GetVerticalScrollBarVisibility(Control control) => control.GetValue(VerticalScrollBarVisibilityProperty);
        public static void SetVerticalScrollBarVisibility(Control control, ScrollBarVisibility value) => control.SetValue(VerticalScrollBarVisibilityProperty, value);
        public static SnapPointsAlignment GetVerticalSnapPointsAlignment(Control control) => control.GetValue(VerticalSnapPointsAlignmentProperty);
        public static void SetVerticalSnapPointsAlignment(Control control, SnapPointsAlignment value) => control.SetValue(VerticalSnapPointsAlignmentProperty, value);
        public static SnapPointsType GetVerticalSnapPointsType(Control control) => control.GetValue(VerticalSnapPointsTypeProperty);
        public static void SetVerticalSnapPointsType(Control control, SnapPointsType value) => control.SetValue(VerticalSnapPointsTypeProperty, value);
    }

    public partial class ItemsControl
    {
        private static readonly object s_defaultRecycleKey = new();
        private static readonly System.Runtime.CompilerServices.ConditionalWeakTable<object, System.Runtime.CompilerServices.StrongBox<long>> s_recycleKeys = new();
        private static long s_nextRecycleKey;

        private ItemCollection? _items;
        private Templates.IDataTemplate? _displayTemplate;
        private ItemsSourceView? _itemsView;
        private ItemsSourceView? _shownView;
        private Generators.ItemContainerGenerator? _itemContainerGenerator;

        static ItemsControl()
        {
            ItemsPanelProperty.OverrideDefaultValue<ItemsControl>(new Templates.FuncTemplate<Panel>(static () => new StackPanel()));
            var virtualizing = new Templates.FuncTemplate<Panel>(static () => new VirtualizingStackPanel());
            ItemsPanelProperty.OverrideDefaultValue(typeof(ListBox), virtualizing);
            ItemsPanelProperty.OverrideDefaultValue(typeof(ComboBox), virtualizing);
            var wrapping = new Templates.FuncTemplate<Panel>(static () => new WrapPanel());
            ItemsPanelProperty.OverrideDefaultValue(typeof(TabControl), wrapping);
            ItemsPanelProperty.OverrideDefaultValue(typeof(TabStrip), wrapping);
            ItemsPanelProperty.OverrideDefaultValue(typeof(Menu), new Templates.FuncTemplate<Panel>(static () => new StackPanel { Orientation = Orientation.Horizontal }));
            ItemsPanelProperty.OverrideDefaultValue(typeof(Carousel), new Templates.FuncTemplate<Panel>(static () => new VirtualizingCarouselPanel()));
            FerroElementBridge.PanelBuilder = static template => (s_built = (template as ITemplate<Panel>)?.Build() ?? (template as ITemplate<Control>)?.Build())?.EnsureElement() ?? 0;
        }

        protected static object DefaultRecycleKey => s_defaultRecycleKey;

        /// <summary>What a template built last for FerroUI, which puts it into the tree next: until then nobody else refers to it.</summary>
        private static Control? s_built;

        [global::Avalonia.Metadata.Content]
        public ItemCollection Items
        {
            get
            {
                if (_items != null) return _items;
                _items = new ItemCollection();
                if (ItemsSource is { } source) _items.SetItemsSource(source);
                return _items;
            }
        }

        public int ItemCount => ItemsView.Count;

        public ItemsSourceView ItemsView
        {
            get
            {
                var source = ItemsSource ?? (IEnumerable?)Items;
                if (_itemsView == null || !ReferenceEquals(_itemsView.Source, source))
                    _itemsView = ItemsSourceView.GetOrCreate(source);
                return _itemsView;
            }
        }

        public ItemsPresenter? Presenter { get; private set; }
        internal void SetPresenterInternal(ItemsPresenter? presenter) => Presenter = presenter;

        /// <summary>The panel FerroUI made from <see cref="ItemsPanel"/>.</summary>
        public Panel? ItemsPanelRoot => FerroNative.IsAvailable ? FerroElementBridge.PanelOf(FerroHandle) as Panel : null;

        public Generators.ItemContainerGenerator ItemContainerGenerator => _itemContainerGenerator ??= new Generators.ItemContainerGenerator(this);

        protected override void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            RequestHooks(handle, FerroHooks.Items);
            FerroElementBridge.SetPartTemplate(handle, 1, ItemsPanelProperty.GetDefaultValue(GetType()));
            ShowItems(handle);
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            var h = FerroHandle;
            if (h == 0 || !FerroNative.IsAvailable) return;
            if (change.Property == ItemsSourceProperty)
            {
                _items?.SetItemsSource(ItemsSource);
                ShowItems(h);
            }
            else if (change.Property == ItemsPanelProperty) FerroElementBridge.SetPartTemplate(h, 1, ItemsPanel);
            else if (change.Property == ItemTemplateProperty || change.Property == ItemContainerThemeProperty || change.Property == DisplayMemberBindingProperty)
            {
                _displayTemplate = null;
                FerroElementBridge.SetItemsTemplated(h, EffectiveItemTemplate != null);
                RefreshContainers();
            }
        }

        /// <summary>Gives FerroUI the items: how many there are and how they change. What an item is stays here.</summary>
        private void ShowItems(ulong handle)
        {
            if (_shownView != null) _shownView.CollectionChanged -= OnItemsViewChanged;
            _shownView = ItemsView;
            _shownView.CollectionChanged += OnItemsViewChanged;
            if (_shownView.Count > 0) ParentItems(null, _shownView);
            ResetItems(handle);
            RaisePropertyChanged(ItemCountProperty, -1, _shownView.Count);
        }

        private protected virtual void ResetItems(ulong handle) => FerroElementBridge.ItemsReset(handle, ItemsView.Count);

        /// <summary>An item that is a control is a logical child whether it is shown or not.</summary>
        private void ParentItems(IEnumerable? removed, IEnumerable? added)
        {
            if (removed != null)
                foreach (var item in removed)
                    if (item is Control control) LogicalChildren.Remove(control);
            if (added != null)
                foreach (var item in added)
                    if (item is Control control && control.Parent == null) LogicalChildren.Add(control);
        }

        private void OnItemsViewChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            var h = FerroHandle;
            if (h == 0 || !FerroNative.IsAvailable) return;
            if (e.Action != NotifyCollectionChangedAction.Move) ParentItems(e.OldItems, e.Action == NotifyCollectionChangedAction.Reset ? ItemsView : e.NewItems);
            switch (e.Action)
            {
                case NotifyCollectionChangedAction.Add when e.NewStartingIndex >= 0:
                    FerroElementBridge.ItemsAdded(h, e.NewStartingIndex, e.NewItems!.Count);
                    break;
                case NotifyCollectionChangedAction.Remove when e.OldStartingIndex >= 0:
                    FerroElementBridge.ItemsRemoved(h, e.OldStartingIndex, e.OldItems!.Count);
                    break;
                case NotifyCollectionChangedAction.Replace when e.NewStartingIndex >= 0 && e.OldItems!.Count == e.NewItems!.Count:
                    FerroElementBridge.ItemsReplaced(h, e.NewStartingIndex, e.NewItems.Count);
                    break;
                case NotifyCollectionChangedAction.Move when e.OldStartingIndex >= 0 && e.NewStartingIndex >= 0:
                    FerroElementBridge.ItemsMoved(h, e.OldStartingIndex, e.OldItems!.Count, e.NewStartingIndex);
                    if (ItemsPanelRoot is { } panel and not VirtualizingPanel) panel.SortContainers(this);
                    break;
                default:
                    ResetItems(h);
                    break;
            }
            RaisePropertyChanged(ItemCountProperty, -1, ItemsView.Count);
        }

        protected void RefreshContainers()
        {
            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable) ResetItems(h);
        }

        private Templates.IDataTemplate? EffectiveItemTemplate => ItemTemplate ?? (DisplayMemberBinding is { } display
            ? _displayTemplate ??= new Templates.FuncDataTemplate<object?>((_, _) => new TextBlock { [!TextBlock.TextProperty] = display }) : null);

        internal override string? ElementItemText(int index)
        {
            var item = ItemAt(index);
            while (item is ContentControl control) item = control.Content;
            return item is HeaderedItemsControl headered ? headered.Header?.ToString() : item is Control ? null : item?.ToString();
        }

        internal override ulong ElementBuildItem(int index)
        {
            if (EffectiveItemTemplate?.Build(ItemAt(index)) is not { } built) return 0;
            built.DataContext = ItemAt(index);
            AdoptLogicalChild(built);
            return built.EnsureElement();
        }

        private object? ItemAt(int index) => (uint)index < (uint)ItemsView.Count ? ItemsView[index] : null;

        protected internal virtual bool NeedsContainerOverride(object? item, int index, out object? recycleKey)
        {
            recycleKey = s_defaultRecycleKey;
            bool isContainer = this switch
            {
                ComboBox => item is ComboBoxItem,
                ListBox => item is ListBoxItem,
                TabControl => item is TabItem,
                Avalonia.Controls.Primitives.TabStrip => item is Avalonia.Controls.Primitives.TabStripItem or TabItem,
                TreeView or TreeViewItem => item is TreeViewItem,
                MenuBase or MenuItem or MenuFlyoutPresenter => item is MenuItem or Separator,
                _ => item is Control,
            };
            if (isContainer) recycleKey = null;
            return !isContainer;
        }

        protected bool NeedsContainer<T>(object? item, out object? recycleKey) where T : Control
        {
            recycleKey = item is T ? null : s_defaultRecycleKey;
            return item is not T;
        }

        protected internal virtual Control CreateContainerForItemOverride(object? item, int index, object? recycleKey) => this switch
        {
            ComboBox => new ComboBoxItem(),
            ListBox => new ListBoxItem(),
            TabControl => new TabItem(),
            Avalonia.Controls.Primitives.TabStrip => new Avalonia.Controls.Primitives.TabStripItem(),
            TreeView or TreeViewItem => new TreeViewItem(),
            MenuBase or MenuItem or MenuFlyoutPresenter => new MenuItem(),
            _ => new ContentPresenter(),
        };

        protected internal virtual void PrepareContainerForItemOverride(Control container, object? item, int index)
        {
            if (ReferenceEquals(container, item)) return;
            var template = EffectiveItemTemplate;
            static void SetIfUnset<T>(Control target, StyledProperty<T> property, T value)
            {
                if (!target.IsSet(property)) target.SetCurrentValue(property, value);
            }
            switch (container)
            {
                case HeaderedContentControl hcc:
                    SetIfUnset(hcc, ContentControl.ContentProperty, item!);
                    if (item is not Visual) SetIfUnset(hcc, HeaderedContentControl.HeaderProperty, item!);
                    if (template != null) SetIfUnset(hcc, HeaderedContentControl.HeaderTemplateProperty, template);
                    break;
                case ContentControl cc:
                    SetIfUnset(cc, ContentControl.ContentProperty, item!);
                    if (template != null) SetIfUnset(cc, ContentControl.ContentTemplateProperty, template);
                    break;
                case ContentPresenter cp:
                    if (template != null) SetIfUnset(cp, ContentPresenter.ContentTemplateProperty, template);
                    SetIfUnset(cp, ContentPresenter.ContentProperty, item!);
                    break;
                case ItemsControl ic:
                    if (template != null) SetIfUnset(ic, ItemTemplateProperty, template);
                    if (ItemContainerTheme is { } containerTheme) SetIfUnset(ic, ItemContainerThemeProperty, containerTheme);
                    break;
            }
            if (container is HeaderedItemsControl hic)
            {
                SetIfUnset(hic, HeaderedItemsControl.HeaderProperty, item!);
                SetIfUnset(hic, HeaderedItemsControl.HeaderTemplateProperty, template!);
                hic.PrepareItemContainer(this);
            }
            else if (container is HeaderedSelectingItemsControl hsic)
            {
                SetIfUnset(hsic, HeaderedSelectingItemsControl.HeaderProperty, item!);
                SetIfUnset(hsic, HeaderedSelectingItemsControl.HeaderTemplateProperty, template!);
                hsic.PrepareItemContainer(this);
            }
        }

        protected internal virtual void ContainerForItemPreparedOverride(Control container, object? item, int index) { }
        protected internal virtual void ClearContainerForItemOverride(Control container)
        {
            switch (container)
            {
                case HeaderedContentControl hcc:
                    hcc.ClearValue(ContentControl.ContentProperty);
                    hcc.ClearValue(HeaderedContentControl.HeaderProperty);
                    hcc.ClearValue(HeaderedContentControl.HeaderTemplateProperty);
                    break;
                case ContentControl cc:
                    cc.ClearValue(ContentControl.ContentProperty);
                    cc.ClearValue(ContentControl.ContentTemplateProperty);
                    break;
                case ContentPresenter cp:
                    cp.ClearValue(ContentPresenter.ContentProperty);
                    cp.ClearValue(ContentPresenter.ContentTemplateProperty);
                    break;
                case ItemsControl ic:
                    ic.ClearValue(ItemTemplateProperty);
                    ic.ClearValue(ItemContainerThemeProperty);
                    break;
            }
            if (container is HeaderedItemsControl hic)
            {
                hic.ClearValue(HeaderedItemsControl.HeaderProperty);
                hic.ClearValue(HeaderedItemsControl.HeaderTemplateProperty);
            }
            else if (container is HeaderedSelectingItemsControl hsic)
            {
                hsic.ClearValue(HeaderedSelectingItemsControl.HeaderProperty);
                hsic.ClearValue(HeaderedSelectingItemsControl.HeaderTemplateProperty);
            }
        }
        internal void NotifyContainerIndexChanged(Control container, int oldIndex, int newIndex) => ContainerIndexChangedOverride(container, oldIndex, newIndex);

        private static long RecycleKeyOf(object? key)
            => key is null ? 0 : s_recycleKeys.GetValue(key, static _ => new(System.Threading.Interlocked.Increment(ref s_nextRecycleKey))).Value;

        internal override bool ElementNeedsContainer(int index, out long recycleKey)
        {
            bool needs = NeedsContainerOverride(ItemAt(index), index, out var key);
            recycleKey = RecycleKeyOf(key);
            return needs;
        }

        internal override ulong ElementCreateContainer(int index, long recycleKey)
        {
            var item = ItemAt(index);
            var container = NeedsContainerOverride(item, index, out var key) ? CreateContainerForItemOverride(item, index, key) : (Control)item!;
            container.IsRecycledContainer = recycleKey != 0;
            // The .NET tree holds the container, so that it lives as long as FerroUI may use it again.
            if (container.Parent == null) AdoptLogicalChild(container);
            return container.EnsureElement();
        }

        internal override void ElementPrepareContainer(Visual? element, int index)
        {
            if (element is not Control container) return;
            var item = ItemAt(index);
            if (container.Parent == null) AdoptLogicalChild(container);
            if (container.IsRecycledContainer) container.AdoptVisibility(true);
            PreparingContainer?.Invoke(this, new ContainerPreparedEventArgs(container, index));
            if (ItemContainerTheme is { } theme && !container.IsSet(ThemeProperty)) container.Theme = theme;
            if (!ReferenceEquals(container, item)) container.DataContext = item;
            PrepareContainerForItemOverride(container, item, index);
        }

        internal override void ElementContainerPrepared(Visual? element, int index)
        {
            if (element is not Control container) return;
            if (ItemsPanelRoot is { } panel)
            {
                if (panel.VisualParent == null) ((Visual?)Presenter ?? this).AttachVisualChild(panel);
                panel.AdoptContainer(container, index);
            }
            ContainerForItemPreparedOverride(container, ItemAt(index), index);
            ContainerPrepared?.Invoke(this, new ContainerPreparedEventArgs(container, index));
        }

        internal override void ElementContainerIndexChanged(Visual? element, int oldIndex, int newIndex)
        {
            if (element is not Control container) return;
            ContainerIndexChangedOverride(container, oldIndex, newIndex);
            ContainerIndexChanged?.Invoke(this, new ContainerIndexChangedEventArgs(container, oldIndex, newIndex));
        }

        internal override void ElementClearContainer(Visual? element)
        {
            if (element is not Control container) return;
            ClearContainerForItemOverride(container);
            ContainerClearing?.Invoke(this, new ContainerClearingEventArgs(container));
            if (ItemsPanelRoot is not { } panel) return;
            if (panel is VirtualizingPanel && container.IsRecycledContainer)
            {
                container.AdoptVisibility(false);
                return;
            }
            panel.ReleaseContainer(container);
            if (ItemsView.IndexOf(container) < 0) ReleaseLogicalChild(container);
        }

        public event EventHandler<ContainerClearingEventArgs>? ContainerClearing;
        public event EventHandler<ContainerIndexChangedEventArgs>? ContainerIndexChanged;
        public event EventHandler<ContainerPreparedEventArgs>? ContainerPrepared;
        public event EventHandler<ContainerPreparedEventArgs>? PreparingContainer;

        public Control? ContainerFromIndex(int index)
            => index >= 0 && FerroNative.IsAvailable ? FerroElementBridge.ContainerFromIndex(FerroHandle, index) as Control : null;

        public Control? ContainerFromItem(object item) => ContainerFromIndex(ItemsView.IndexOf(item));

        public int IndexFromContainer(Control container)
            => container != null && FerroNative.IsAvailable ? FerroElementBridge.IndexFromContainer(FerroHandle, container.FerroHandle) : -1;

        public object? ItemFromContainer(Control container) => ItemAt(IndexFromContainer(container));

        public IEnumerable<Control> GetRealizedContainers()
        {
            return Array.ConvertAll(ElementsOf(4), static handle => Existing<Control>(handle, static () => new ContentControl())!);
        }

        public void ScrollIntoView(int index)
        {
            if (index >= 0 && index < ItemCount && FerroNative.IsAvailable) FerroElementBridge.ScrollIntoView(FerroHandle, index);
        }

        public void ScrollIntoView(object item) => ScrollIntoView(ItemsView.IndexOf(item));

        public static ItemsControl? ItemsControlFromItemContainer(Control container)
        {
            for (var parent = container.Parent; parent != null; parent = parent.Parent)
                if (parent is ItemsControl owner) return owner;
            return null;
        }
    }

    public partial class ContainerPreparedEventArgs
    {
        public ContainerPreparedEventArgs(Control container, int index) { Container = container; Index = index; }
        public Control Container { get; } = null!;
        public int Index { get; }
    }

    public partial class ContainerClearingEventArgs
    {
        public ContainerClearingEventArgs(Control container) => Container = container;
        public Control Container { get; } = null!;
    }

    public partial class ContainerIndexChangedEventArgs
    {
        public ContainerIndexChangedEventArgs(Control container, int oldIndex, int newIndex) { Container = container; OldIndex = oldIndex; NewIndex = newIndex; }
        public Control Container { get; } = null!;
        public int NewIndex { get; }
        public int OldIndex { get; }
    }

    /// <summary>The items of a control: its own ones, or those of its source, which are changed there only.</summary>
    public partial class ItemCollection
    {
        private readonly AvaloniaList<object?> _own = new();
        private bool _hasSource;

        internal ItemCollection() => SetSource(_own);

        internal void SetItemsSource(IEnumerable? source)
        {
            if (source != null && !_hasSource && _own.Count > 0) throw new InvalidOperationException("Items collection must be empty before using ItemsSource.");
            _hasSource = source != null;
            SetSource(source ?? _own);
            RaiseReset();
        }

        private AvaloniaList<object?> Own => !_hasSource ? _own
            : throw new InvalidOperationException("Operation is not valid while ItemsSource is in use. Access and modify elements with ItemsControl.ItemsSource instead.");

        public new object? this[int index] { get => base[index]; set => Own[index] = value; }
        public bool IsReadOnly => _hasSource;
        public int Add(object? value) { Own.Add(value); return _own.Count - 1; }
        public void Clear() => Own.Clear();
        public void Insert(int index, object? value) => Own.Insert(index, value);
        public bool Remove(object? value) => Own.Remove(value);
        public void RemoveAt(int index) => Own.RemoveAt(index);
    }

    public partial class TopLevel : Avalonia.Layout.ILayoutRoot
    {
        private readonly Avalonia.Platform.ITopLevelImpl? _platformImpl;
        private Size _clientSize;
        private Avalonia.Layout.ILayoutManager? _layoutManager;
        internal double? OverrideRenderScaling;
        internal readonly List<Avalonia.Controls.Primitives.Popup> _openedPopups = new();
        private Screens? _screens;
        private Avalonia.Input.FocusManager? _focusManager;

        internal static Func<bool>? SupportsWindowPositioningProvider;
        internal static Func<bool>? UseLogicalDesktopCoordinatesProvider;

        /// <summary>The roots that are still there, which take the variant of the application.</summary>
        private static readonly List<WeakReference<TopLevel>> s_all = new();

        private protected override Styling.ThemeVariant? OuterThemeVariant => Application.Current?.ActualThemeVariant;

        /// <summary>The styles of the application are around those of every window.</summary>
        internal override Styling.IStyleHost? GetStylingParentCore() => base.GetStylingParentCore() ?? Application.Current;

        /// <summary>Does something with each root that takes its styles and its variant from the application.</summary>
        internal static void ForEachRoot(Action<TopLevel> action)
        {
            foreach (var known in s_all.ToArray())
                if (!known.TryGetTarget(out var root)) s_all.Remove(known);
                else if (root.Parent is null) action(root);
        }

        internal static void OnApplicationThemeVariantChanged() => ForEachRoot(static root =>
        {
            if (root.RequestedThemeVariant is null || root.RequestedThemeVariant == Styling.ThemeVariant.Default) root.RaiseActualThemeVariantChanged();
        });

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == RequestedThemeVariantProperty) SetLocalThemeVariant(RequestedThemeVariant);
        }

        public TopLevel(Avalonia.Platform.ITopLevelImpl? impl)
        {
            s_all.Add(new WeakReference<TopLevel>(this));
            _platformImpl = impl;
            if (impl != null && this is not WindowBase)
                AttachAsVisualRoot();
        }

        public Avalonia.Platform.ITopLevelImpl? PlatformImpl => _platformImpl;
        public Avalonia.Controls.Platform.IInputPane? InputPane => _platformImpl?.TryGetFeature(typeof(Avalonia.Controls.Platform.IInputPane)) as Avalonia.Controls.Platform.IInputPane;

        double Avalonia.Layout.ILayoutRoot.LayoutScaling => RenderScaling;
        Avalonia.Layout.ILayoutManager Avalonia.Layout.ILayoutRoot.LayoutManager => LayoutManager;
        Avalonia.Layout.Layoutable? Avalonia.Layout.ILayoutRoot.RootVisual => this;

        public Avalonia.Input.IFocusManager FocusManager => _focusManager ??= new Avalonia.Input.FocusManager(this);

        internal Avalonia.Layout.ILayoutManager LayoutManager =>
            _layoutManager ??= new Avalonia.Layout.FerroLayoutManager(this, () =>
            {
                if (this is Window win && win.SizeToContent != SizeToContent.Manual)
                {
                    return win.SizeToContent switch
                    {
                        SizeToContent.WidthAndHeight => Size.Infinity,
                        SizeToContent.Width => new Size(double.PositiveInfinity, ClientSize.Height),
                        SizeToContent.Height => new Size(ClientSize.Width, double.PositiveInfinity),
                        _ => ClientSize,
                    };
                }
                return ClientSize;
            });

        public virtual IReadOnlyList<Avalonia.Controls.Primitives.Popup> OpenedPopups => _openedPopups;

        public Screens Screens => _screens ??= new Screens();

        public Size ClientSize
        {
            get => _clientSize.Width > 0 || _clientSize.Height > 0
                ? _clientSize
                : new(double.IsNaN(Width) ? 800 : Width, double.IsNaN(Height) ? 600 : Height);
            protected set => _clientSize = value;
        }

        public double RenderScaling
        {
            get
            {
                if (OverrideRenderScaling.HasValue)
                    return OverrideRenderScaling.Value;
                if (_platformImpl != null && _platformImpl.RenderScaling > 0)
                    return _platformImpl.RenderScaling;
                var h = FerroHandle;
                if (h != 0 && FerroNative.IsAvailable)
                    return FerroNative.GetRenderScaling(h);
                return 1.0;
            }
        }

        internal void SetRenderScalingInternal(double scaling)
        {
            if (scaling <= 0 || double.IsNaN(scaling) || double.IsInfinity(scaling))
                return;
            OverrideRenderScaling = scaling;
            if (FerroHandle is not 0 and var h && FerroNative.IsAvailable) FerroElementBridge.SetWindowScaling(h, scaling);
            ScalingChanged?.Invoke(this, EventArgs.Empty);
        }

        public void RequestAnimationFrame(Action<TimeSpan> action)
        {
            if (action is null) return;
            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable)
            {
                FerroSharedRing.GetOrInit().Flush();
                FerroNative.RequestAnimationFrame(h, action);
            }
        }

        public static TopLevel? GetTopLevel(Visual? visual)
        {
            if (visual is TopLevel own) return own;
            if (visual?.VisualRoot is TopLevel root) return root;
            for (Visual? cur = visual; cur != null; cur = cur.VisualParent)
                if (cur is TopLevel tl) return tl;
            return null;
        }

        protected virtual void OnOpened(EventArgs e) => Opened?.Invoke(this, e);
        protected virtual void OnClosed(EventArgs e) => Closed?.Invoke(this, e);
        protected internal void RaiseOpened() => OnOpened(EventArgs.Empty);
        protected internal void RaiseClosed() => OnClosed(EventArgs.Empty);
    }

    public partial class WindowBase
    {
        public WindowBase(Avalonia.Platform.IWindowBaseImpl? impl) : base(impl) { }
        public WindowBase(Avalonia.Platform.IWindowBaseImpl? impl, IAvaloniaDependencyResolver? dependencyResolver) : base(impl) { }
        protected internal WindowBase() : base(null) { }
        public new Avalonia.Platform.IWindowBaseImpl? PlatformImpl => base.PlatformImpl as Avalonia.Platform.IWindowBaseImpl;
    }

    public partial class Window
    {
        public Window() : this(TryCreatePlatformWindowImpl()) { }
        public Window(Avalonia.Platform.IWindowImpl? impl) : base(impl) { }

        private static Avalonia.Platform.IWindowImpl? TryCreatePlatformWindowImpl()
        {
            try
            {
                return AvaloniaLocator.Current.GetService<Avalonia.Platform.IWindowingPlatform>()?.CreateWindow();
            }
            catch
            {
                return null;
            }
        }

        public new Avalonia.Platform.IWindowImpl? PlatformImpl => base.PlatformImpl as Avalonia.Platform.IWindowImpl;

        public bool IsShown { get; private set; }

        public PixelPoint Position
        {
            get => EffectivePosition;
            set
            {
                if (SupportsWindowPositioningProvider?.Invoke() == false)
                {
                    PositionInternal = PixelPoint.Origin;
                    return;
                }
                if (PositionInternal == value) return;
                PositionInternal = value;
                RaisePositionChanged(value);
            }
        }

        /// <summary>The windows that are open: one lives until it closes, whoever refers to it.</summary>
        private static readonly HashSet<Window> s_open = new();

        internal void PrepareForDisplay(bool showWindowNow, Window? owner = null, bool isModal = false)
        {
            IsShown = true;
            s_open.Add(this);
            if (showWindowNow)
            {
                // A window of FerroUI shows itself when it becomes visible: it is shown below, once the elements know
                // their window.
                IsSyncSuspended = true;
                SetCurrentValue(IsVisibleProperty, true);
                IsSyncSuspended = false;
            }
            double w = Width;
            double hgt = Height;
            if (double.IsNaN(w) || w <= 0) w = 800;
            if (double.IsNaN(hgt) || hgt <= 0) hgt = 600;
            ClientSize = new Size(w, hgt);

            AttachAsVisualRoot();
            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable)
            {
                FerroSharedRing.GetOrInit().Flush();
                if (owner != null) FerroNative.Check(FerroImports.WindowShowOver(h, owner.FerroHandle, isModal));
                else if (showWindowNow) FerroElementBridge.ShowWindow(h);
                if (SizeToContent != SizeToContent.Manual)
                {
                    var size = Bounds.Size;
                    if (size.Width > 0 && size.Height > 0) (w, hgt) = (size.Width, size.Height);
                    ClientSize = new Size(w, hgt);
                }
                else
                {
                    FerroElementBridge.LayoutWindow(h, w, hgt);
                }
            }
            MarkLoaded();
            // What shows the focus comes from the style of this layer.
            if (Application.Current is { Styles.Count: > 0 }) Primitives.AdornerLayer.GetAdornerLayer(this);
            RaiseEvent(new RoutedEventArgs(WindowOpenedEvent));
            RaiseOpened();
        }

        public override void Show() => PrepareForDisplay(showWindowNow: true);

        private object? _dialogResult;

        public void Show(Window owner)
        {
            ArgumentNullException.ThrowIfNull(owner);
            Owner = owner;
            PrepareForDisplay(showWindowNow: true, owner);
        }

        public Task ShowDialog(Window owner) => ShowDialog<object>(owner);

        /// <summary>Shows the window over its owner, which takes no input until the window closes.</summary>
        public Task<TResult> ShowDialog<TResult>(Window owner)
        {
            ArgumentNullException.ThrowIfNull(owner);
            if (IsShown) throw new InvalidOperationException("The window is already being shown.");
            var result = new TaskCompletionSource<TResult>();
            void End(object? sender, EventArgs e)
            {
                Closed -= End;
                Owner = null;
                result.TrySetResult(_dialogResult is TResult value ? value : default!);
            }
            Closed += End;
            _dialogResult = null;
            Owner = owner;
            PrepareForDisplay(showWindowNow: true, owner, isModal: true);
            return result.Task;
        }

        public void BeginMoveDrag(Avalonia.Input.PointerPressedEventArgs e) => FerroImports.WindowDrag(FerroHandle, -1);
        public void BeginResizeDrag(WindowEdge edge, Avalonia.Input.PointerPressedEventArgs e) => FerroImports.WindowDrag(FerroHandle, (int)edge);

        public event EventHandler<WindowClosingEventArgs>? Closing;

        protected virtual void OnClosing(WindowClosingEventArgs e) => Closing?.Invoke(this, e);

        protected override void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            EnsureElement(handle);
        }

        /// <summary>Closes the window of FerroUI, which asks <see cref="Closing"/> first and then tells it is closed.</summary>
        public void Close()
        {
            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable)
            {
                FerroSharedRing.FlushIfPending();
                FerroElementBridge.CloseWindow(h);
            }
            else if (!OnElementClosing((int)WindowCloseReason.WindowClosing, isProgrammatic: true)) OnElementClosed();
        }

        public void Close(object? dialogResult)
        {
            _dialogResult = dialogResult;
            Close();
        }

        internal override bool OnElementClosing(int reason, bool isProgrammatic)
        {
            var args = new WindowClosingEventArgs(_closeReason ?? (WindowCloseReason)reason, isProgrammatic);
            OnClosing(args);
            return args.Cancel && !_closesAnyway;
        }

        private WindowCloseReason? _closeReason;
        private bool _closesAnyway;

        /// <summary>Closes the window for the application, with <paramref name="anyway"/> also where a handler wants it to stay.</summary>
        internal void Close(WindowCloseReason reason, bool anyway)
        {
            (_closeReason, _closesAnyway) = (reason, anyway);
            try { Close(); }
            finally { (_closeReason, _closesAnyway) = (null, false); }
        }

        static Window()
        {
            WindowOpenedEvent.KeepManaged();
            WindowClosedEvent.KeepManaged();
        }

        internal override void OnElementClosed()
        {
            IsShown = false;
            s_open.Remove(this);
            foreach (var p in _openedPopups.ToArray())
                p.Close();
            RaiseEvent(new RoutedEventArgs(WindowClosedEvent));
            DetachAsVisualRoot();
            RaiseClosed();
        }

        public override void Hide()
        {
            IsShown = false;
            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable) FerroElementBridge.HideWindow(h);
            SetCurrentValue(IsVisibleProperty, false);
        }
    }

    public partial class WindowClosingEventArgs
    {
        internal WindowClosingEventArgs(WindowCloseReason reason, bool isProgrammatic)
        {
            CloseReason = reason;
            IsProgrammatic = isProgrammatic;
        }

        public WindowCloseReason CloseReason { get; }
        public bool IsProgrammatic { get; }
    }

    public partial class TextBlock
    {
        private InlineCollection? _inlines;

        public TextBlock() { }

        [global::Avalonia.Metadata.Content]
        public InlineCollection? Inlines
        {
            get => _inlines ?? CreateInlines();
            set
            {
                if (ReferenceEquals(_inlines, value)) return;
                _inlines?.SetHost(null);
                _inlines = value;
                SetDirectStoreValue(InlinesProperty, value);
                if (value != null) value.SetHost(this);
                else InlineCollection.Send(this, null);
            }
        }

        private InlineCollection CreateInlines()
        {
            _inlines = new InlineCollection();
            SetDirectStoreValue(InlinesProperty, _inlines);
            _inlines.SetHost(this);
            return _inlines;
        }
    }
}

namespace Avalonia.Controls.Documents
{
    public abstract partial class TextElement
    {
        public static FontFamily GetFontFamily(Control control) => control.GetValue(FontFamilyProperty);
        public static void SetFontFamily(Control control, FontFamily value) => control.SetValue(FontFamilyProperty, value);
        public static FontFeatureCollection GetFontFeatures(Control control) => control.GetValue(FontFeaturesProperty);
        public static void SetFontFeatures(Control control, FontFeatureCollection value) => control.SetValue(FontFeaturesProperty, value);
        public static double GetFontSize(Control control) => control.GetValue(FontSizeProperty);
        public static void SetFontSize(Control control, double value) => control.SetValue(FontSizeProperty, value);
        public static FontStretch GetFontStretch(Control control) => control.GetValue(FontStretchProperty);
        public static void SetFontStretch(Control control, FontStretch value) => control.SetValue(FontStretchProperty, value);
        public static FontStyle GetFontStyle(Control control) => control.GetValue(FontStyleProperty);
        public static void SetFontStyle(Control control, FontStyle value) => control.SetValue(FontStyleProperty, value);
        public static FontVariationSettings GetFontVariations(Control control) => control.GetValue(FontVariationsProperty);
        public static void SetFontVariations(Control control, FontVariationSettings value) => control.SetValue(FontVariationsProperty, value);
        public static FontWeight GetFontWeight(Control control) => control.GetValue(FontWeightProperty);
        public static void SetFontWeight(Control control, FontWeight value) => control.SetValue(FontWeightProperty, value);
        public static IBrush GetForeground(Control control) => control.GetValue(ForegroundProperty);
        public static void SetForeground(Control control, IBrush value) => control.SetValue(ForegroundProperty, value);
        public static double GetLetterSpacing(Control control) => control.GetValue(LetterSpacingProperty);
        public static void SetLetterSpacing(Control control, double value) => control.SetValue(LetterSpacingProperty, value);
    }

    /// <summary>What a text block or a span has: FerroUI gets the inlines, .NET keeps them as children of it.</summary>
    public partial class InlineCollection
    {
        private StyledElement? _host;

        public InlineCollection()
        {
            ResetBehavior = ResetBehavior.Remove;
            CollectionChanged += OnInlinesChanged;
        }

        public void Add(string text) => Add(new Run(text));
        public void Add(Control control) => Add(new InlineUIContainer(control));
        public string? Text => Count == 0 ? null : string.Concat(this.Select(TextOf));

        private static string? TextOf(Inline inline) => inline switch { Run run => run.Text, LineBreak => Environment.NewLine, Span span => span.Inlines?.Text, _ => null };

        internal void SetHost(StyledElement? host)
        {
            if (_host is { } before) foreach (var inline in this) before.ReleaseLogicalChild(inline);
            _host = host;
            if (host is null) return;
            foreach (var inline in this) host.AdoptLogicalChild(inline);
            if (Count != 0) Send(host, this);
        }

        private void OnInlinesChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            if (_host is not { } host) return;
            foreach (Inline inline in e.OldItems ?? Array.Empty<Inline>()) host.ReleaseLogicalChild(inline);
            foreach (Inline inline in e.NewItems ?? Array.Empty<Inline>()) host.AdoptLogicalChild(inline);
            Send(host, this);
        }

        internal static void Send(StyledElement host, InlineCollection? inlines)
        {
            var handle = host.FerroHandle;
            if (handle == 0 || !FerroNative.IsAvailable) return;
            int count = inlines?.Count ?? 0;
            Span<ulong> handles = count <= 64 ? stackalloc ulong[count] : new ulong[count];
            for (int i = 0; i < count; i++) handles[i] = inlines![i].FerroHandle;
            FerroNative.TextBlockSetInlines(handle, handles);
        }
    }

    public partial class Run
    {
        public Run() { }
        public Run(string? text) { Text = text!; }
    }

    public partial class Span
    {
        public Span() => Inlines = new InlineCollection();

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property != InlinesProperty) return;
            (change.OldValue as InlineCollection)?.SetHost(null);
            (change.NewValue as InlineCollection)?.SetHost(this);
        }

        void Avalonia.Metadata.IAddChild<Inline>.AddChild(Inline child) => Inlines.Add(child);
        void Avalonia.Metadata.IAddChild<Control>.AddChild(Control child) => Inlines.Add(child);
        void Avalonia.Metadata.IAddChild<string>.AddChild(string child) => Inlines.Add(child);
    }
}

namespace Avalonia.Controls.Shapes
{
    public partial class Path
    {
    }
}

namespace Avalonia.Controls.Templates
{
    public partial class FuncTemplate<TControl>
    {
        private readonly Func<TControl>? _func;
        public FuncTemplate(Func<TControl> func) { _func = func; }
        public TControl Build() => _func != null ? _func() : default!;
        object Avalonia.Styling.ITemplate.Build() => Build()!;
    }

    public partial class FuncTemplate<TParam, TControl>
    {
        private readonly Func<TParam, INameScope, TControl>? _func;
        public FuncTemplate(Func<TParam, INameScope, TControl> func) { _func = func; }
        public TControl Build(TParam param) => _func != null ? _func(param, new NameScope()) : default!;

        protected (TControl, INameScope) BuildWithNameScope(TParam param)
        {
            var scope = new NameScope();
            var result = _func != null ? _func(param, scope) : default!;
            scope.Complete();
            return (result, scope);
        }
    }

    public partial class FuncControlTemplate
    {
        public FuncControlTemplate(Func<Primitives.TemplatedControl, INameScope, Control> build) : base(build) { }
        protected internal FuncControlTemplate() : base((_, _) => null!) { }

        public new TemplateResult<Control>? Build(Primitives.TemplatedControl param)
        {
            var (control, scope) = BuildWithNameScope(param);
            return control != null ? new TemplateResult<Control>(control, scope) : null;
        }
    }

    public partial class FuncControlTemplate<T>
    {
        public FuncControlTemplate(Func<T, INameScope, Control> build)
            : base((ctrl, scope) => build((T)ctrl, scope)) { }
        protected internal FuncControlTemplate() : base((_, _) => null!) { }
    }

    public static partial class FuncTemplateNameScopeExtensions
    {
        public static T RegisterInNameScope<T>(this T control, INameScope scope) where T : StyledElement
        {
            if (control != null && scope != null && !string.IsNullOrEmpty(control.Name))
                scope.Register(control.Name, control);
            return control!;
        }
    }
}

namespace Avalonia.Controls.Primitives
{
    public partial class TemplateAppliedEventArgs
    {
        public TemplateAppliedEventArgs(INameScope nameScope)
            : base(TemplatedControl.TemplateAppliedEvent)
        {
            NameScope = nameScope;
        }

        protected internal TemplateAppliedEventArgs()
            : base(TemplatedControl.TemplateAppliedEvent)
        {
            NameScope = new NameScope();
        }

        public INameScope NameScope { get; }
    }

    /// <summary>
    /// The template is applied by FerroUI (<c>Layoutable::apply_template</c>): one of .NET is built here when it asks
    /// for it, one of a theme of FerroUI is its own.
    /// </summary>
    public partial class TemplatedControl
    {
        private Control? _templateChild;
        private INameScope? _templateScope;

        public sealed override void ApplyTemplate()
        {
            EnsureStylingUpToDate();
            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable) FerroElementBridge.ApplyTemplate(h);
        }

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property != TemplateProperty) return;
            SyncTemplate();
            OnTemplateChanged(change);
        }

        internal override void SendDefault(AvaloniaProperty property, object? value)
        {
            if (property == TemplateProperty) SyncTemplate();
            else base.SendDefault(property, value);
        }

        private void SyncTemplate()
        {
            var h = FerroHandle;
            if (h == 0 || !FerroNative.IsAvailable) return;
            var template = Template;
            if (template != null) RequestHooks(h, FerroHooks.Template);
            FerroElementBridge.SetControlTemplate(h, template, useTheme: template == null && !IsSet(TemplateProperty));
        }

        private void RemoveTemplateChild()
        {
            if (_templateChild is not { } child) return;
            _templateChild = null;
            _templateScope = null;
            ClearTemplatedParentRecursive(child, this);
            using (new AdoptionScope())
            {
                ((ISetLogicalParent)child).SetParent(null);
                VisualChildren.Remove(child);
            }
        }

        internal override ulong BuildElementTemplate(object template, long scope)
        {
            RemoveTemplateChild();
            var result = ((Templates.IControlTemplate)template).Build(this);
            if (result?.Result is not { } child) return 0;
            _templateChild = child;
            _templateScope = result.NameScope;
            AssignTemplatedParentRecursive(child, this);
            using (new AdoptionScope())
            {
                ((ISetLogicalParent)child).SetParent(this);
                VisualChildren.Add(child);
            }
            StyleTemplateSubtreeRecursive(child);
            foreach (var (name, element) in NameScope.NamesOf(result.NameScope))
                if (element is AvaloniaObject { FerroHandle: not 0 } named) FerroElementBridge.RegisterName(scope, name, named.FerroHandle);
            return child.FerroHandle;
        }

        internal override void OnElementTemplateRemoved() => RemoveTemplateChild();

        /// <summary>The template is applied. The parts of one of a theme of FerroUI are no objects of .NET: its scope is empty.</summary>
        internal override void OnElementTemplateApplied()
        {
            var args = new TemplateAppliedEventArgs(_templateScope ?? new NameScope());
            OnOwnTemplateApplied(args);
            OnApplyTemplate(args);
            RaiseEvent(args);
        }

        private static void ClearTemplatedParentRecursive(StyledElement element, TemplatedControl owner)
        {
            if (!ReferenceEquals(element.TemplatedParent, owner)) return;
            element.TemplatedParent = null;
            if (element is ContentPresenter or ItemsPresenter) return;
            var logical = ((ILogical)element).LogicalChildren;
            for (int i = 0; i < logical.Count; i++)
                if (logical[i] is StyledElement child) ClearTemplatedParentRecursive(child, owner);
            if (element is not Visual visual) return;
            var visuals = visual.VisualChildren;
            for (int i = 0; i < visuals.Count; i++) ClearTemplatedParentRecursive(visuals[i], owner);
        }

        protected override void OnAttachedToLogicalTree(LogicalTreeAttachmentEventArgs e)
        {
            base.OnAttachedToLogicalTree(e);
            if (_templateChild is ILogical logical)
                logical.NotifyAttachedToLogicalTree(e);
        }

        protected override void OnDetachedFromLogicalTree(LogicalTreeAttachmentEventArgs e)
        {
            base.OnDetachedFromLogicalTree(e);
            if (_templateChild is ILogical logical)
                logical.NotifyDetachedFromLogicalTree(e);
        }

        /// <summary>Tells the elements of a template whose they are. One that is known to be someone's has told its own: each is
        /// visited once, a child that is in both trees too.</summary>
        private static void AssignTemplatedParentRecursive(StyledElement element, TemplatedControl owner)
        {
            if (element.TemplatedParent != null) return;
            element.TemplatedParent = owner;
            // User content hosted by ContentPresenter/ItemsPresenter belongs to the consumer, not the template!
            if (element is ContentPresenter or ItemsPresenter) return;
            var logical = ((ILogical)element).LogicalChildren;
            for (int i = 0; i < logical.Count; i++)
                if (logical[i] is StyledElement child) AssignTemplatedParentRecursive(child, owner);
            if (element is not Visual visual) return;
            var visuals = visual.VisualChildren;
            for (int i = 0; i < visuals.Count; i++) AssignTemplatedParentRecursive(visuals[i], owner);
        }

        private static void StyleTemplateSubtreeRecursive(StyledElement element)
        {
            element.EnsureStylingUpToDate();
            var lc = ((ILogical)element).LogicalChildren;
            for (int i = 0; i < lc.Count; i++)
            {
                // A child that is a visual child too is visited once, below: twice would double the work at every level.
                if (lc[i] is StyledElement child && !(child is Visual cv && ReferenceEquals(cv.VisualParent, element)))
                    StyleTemplateSubtreeRecursive(child);
            }
            if (element is Visual v)
            {
                var vc = v.VisualChildren;
                for (int i = 0; i < vc.Count; i++)
                    StyleTemplateSubtreeRecursive(vc[i]);
            }
        }

        protected virtual void OnTemplateChanged(AvaloniaPropertyChangedEventArgs e) { }
        protected virtual void OnApplyTemplate(TemplateAppliedEventArgs e) { }

        /// <summary>As <c>OnOwnPropertyChanged</c>, for <see cref="OnApplyTemplate"/>.</summary>
        private protected virtual void OnOwnTemplateApplied(TemplateAppliedEventArgs e) { }
    }
}

namespace Avalonia.Controls.Presenters
{
    /// <summary>FerroUI measures, places and draws the content; a data template of .NET makes the control it is shown by.</summary>
    public partial class ContentPresenter
    {
        private Control? _presentedChild;
        private object? _presentedContent;
        private Templates.IDataTemplate? _presentedTemplate;
        private StyledElement? _presentedBy;
        private Templates.IRecyclingDataTemplate? _recycling;
        internal Control? PresentedChild => _presentedChild;

        /// <summary>The control whose content or header this is: what is shown is its logical child.</summary>
        private StyledElement? Host => TemplatedParent switch
        {
            ContentControl content when Name == "PART_ContentPresenter" => content,
            HeaderedContentControl or HeaderedItemsControl or HeaderedSelectingItemsControl when Name == "PART_HeaderPresenter" => (StyledElement)TemplatedParent,
            _ => null,
        };

        private bool _isShown;

        public sealed override void ApplyTemplate()
        {
            if (!_isShown && ((ILogical)this).IsAttachedToLogicalTree) UpdateChild();
        }

        protected override void OnAttachedToLogicalTree(LogicalTreeAttachmentEventArgs e)
        {
            base.OnAttachedToLogicalTree(e);
            (_isShown, _recycling, _presentedContent, _presentedTemplate) = (false, null, null, null);
        }

        private protected override void OnOwnAttachCompleted()
        {
            base.OnOwnAttachCompleted();
            ApplyTemplate();
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == ContentProperty || change.Property == ContentTemplateProperty)
            {
                _isShown = false;
                if (((ILogical)this).IsAttachedToLogicalTree) UpdateChild();
                else if (_presentedChild != null) Show(null);
                PseudoClasses.Set(":empty", Content is null);
            }
            else if (change.Property == RecognizesAccessKeyProperty && _presentedChild is TextBlock && _presentedContent is not Control)
            {
                _presentedContent = null;
                UpdateChild();
            }
        }

        /// <summary>The control that shows <paramref name="content"/> in <paramref name="host"/>.</summary>
        internal static Control? Build(StyledElement host, object? content, Templates.IDataTemplate? template)
        {
            Templates.IRecyclingDataTemplate? recycling = null;
            var built = Build(host, content, template, null, ref recycling);
            if (built != null && !ReferenceEquals(built, content)) built.DataContext = content;
            return built;
        }

        private static Control? Build(StyledElement host, object? content, Templates.IDataTemplate? template, Control? before, ref Templates.IRecyclingDataTemplate? recycling)
        {
            var last = recycling;
            recycling = null;
            if (template == null && content is null or Control) return (Control?)content;
            if (template?.Match(content!) != true) template = FindDataTemplate(host, content!);
            if (template is Templates.IRecyclingDataTemplate reusing) return (recycling = reusing).Build(content!, ReferenceEquals(reusing, last) ? before : null);
            if (template != null) return template.Build(content!);
            var text = host is ContentPresenter { RecognizesAccessKey: true } ? new AccessText() : new TextBlock();
            text.Text = content?.ToString() ?? string.Empty;
            return text;
        }

        /// <summary>FerroUI shows the content of <paramref name="owner"/> here.</summary>
        internal void Presents(ContentControl owner)
        {
            _presentedChild = owner.Content as Control;
            SetDirectStoreValue(ChildProperty, _presentedChild);
        }

        public void UpdateChild()
        {
            if (_isOfFerro) return;
            var (content, template) = (Content, ContentTemplate);
            _isShown = true;
            if (_presentedChild != null && ReferenceEquals(content, _presentedContent) && ReferenceEquals(template, _presentedTemplate)) return;
            (_presentedContent, _presentedTemplate) = (content, template);
            var next = Build(this, content, template, _presentedChild, ref _recycling);
            if (!ReferenceEquals(_presentedChild, next)) Hide();
            // What is shown inherits its data from here, unless it is a control that was given.
            if (template != null || content is not Control) DataContext = content;
            else ClearValue(DataContextProperty);
            Show(next);
        }

        /// <summary>Takes away what is shown.</summary>
        private void Hide()
        {
            if (_presentedChild is not { } before) return;
            using (new AdoptionScope()) VisualChildren.Remove(before);
            _presentedBy?.ReleaseLogicalChild(before);
            before.InheritFrom(before.Parent);
        }

        private void Show(Control? next)
        {
            var oldChild = _presentedChild;
            if (ReferenceEquals(oldChild, next)) return;
            if (next == null) Hide();
            _presentedChild = next;
            if (next != null)
            {
                _presentedBy = Host ?? this;
                next.InheritFrom(this);
                if (next.Parent == null) _presentedBy.AdoptLogicalChild(next);
                using (new AdoptionScope()) VisualChildren.Add(next);
            }
            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable)
            {
                FerroSharedRing.FlushIfPending();
                if (next != null) FerroNative.SetHandle(h, FerroIds.Properties.Content, next.FerroHandle);
                else FerroNative.Clear(h, FerroIds.Properties.Content);
                FerroElementBridge.UpdateContent(h);
            }
            SetDirectStoreValue(ChildProperty, _presentedChild);
            RaisePropertyChanged(ChildProperty, oldChild!, _presentedChild!);
        }

        internal static Templates.IDataTemplate? FindDataTemplate(StyledElement start, object data)
        {
            for (StyledElement? cur = start; cur != null; cur = cur.Parent ?? (cur is Visual v ? v.VisualParent as StyledElement : null))
            {
                if (cur is Control c && c.DataTemplates is { Count: > 0 } templates)
                {
                    for (int i = 0; i < templates.Count; i++)
                    {
                        var t = templates[i];
                        if (t != null && t.Match(data))
                            return t;
                    }
                }
            }
            if (Application.Current?.DataTemplates is { Count: > 0 } appTemplates)
            {
                for (int i = 0; i < appTemplates.Count; i++)
                {
                    var t = appTemplates[i];
                    if (t != null && t.Match(data))
                        return t;
                }
            }
            return null;
        }
    }
}

namespace Avalonia.Controls
{
    public static partial class ControlExtensions
    {
        public static T? FindControl<T>(this Control control, string name) where T : Control
        {
            if (control is null) throw new ArgumentNullException(nameof(control));
            if (name is null) throw new ArgumentNullException(nameof(name));
            var found = control.FindNameScope()?.Find(name);
            if (found is T typed) return typed;
            return FindDescendantByName<T>(control, name);
        }

        public static T GetControl<T>(this Control control, string name) where T : Control
            => control.FindControl<T>(name) ?? throw new KeyNotFoundException($"Could not find control with Name='{name}' of type {typeof(T).Name}.");

        private static T? FindDescendantByName<T>(Control root, string name) where T : Control
        {
            if (root is T self && string.Equals(self.Name, name, StringComparison.Ordinal))
                return self;
            if (root is ILogical logical)
            {
                foreach (var child in logical.LogicalChildren)
                {
                    if (child is Control cc)
                    {
                        var found = FindDescendantByName<T>(cc, name);
                        if (found != null) return found;
                    }
                }
            }
            foreach (var vchild in root.VisualChildren)
            {
                if (vchild is Control vc)
                {
                    var found = FindDescendantByName<T>(vc, name);
                    if (found != null) return found;
                }
            }
            return null;
        }
    }
}
