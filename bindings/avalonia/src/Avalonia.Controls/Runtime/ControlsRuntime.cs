#nullable enable
using System;
using System.Collections;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.Globalization;
using System.Linq;
using System.Reflection;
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
    /// <summary>
    /// Base Control runtime: caches custom-override reflection metadata once per Type and
    /// registers custom C# user subclasses overriding Render/MeasureOverride/ArrangeOverride
    /// with FerroUI's native foreign-class bridge (`ferro_class_register`).
    /// The adapter is held by a strong field on Control and a weak GCHandle in native,
    /// eliminating managed&lt;-&gt;native GC reference cycles while keeping 100% ApiCompat.
    /// </summary>
    public partial class Control
    {
        private static readonly ConcurrentDictionary<Type, (bool IsCustom, bool HasMeasure, bool HasArrange, bool HasRender)> s_overrideCache = new();
        private ForeignControlAdapter? _foreignAdapter;
        private bool _isLoaded;

        public bool IsLoaded => _isLoaded;

        protected override ulong CreateNativeFerroHandle()
        {
            if (!FerroNative.IsAvailable) return 0;
            var t = GetType();
            var (isCustom, hasMeasure, hasArrange, hasRender) = s_overrideCache.GetOrAdd(t, InspectCustomOverrides);
            if (isCustom)
            {
                FerroNative.EnsureUiInitialized();
                var baseKind = this is Panel ? FerroForeignBase.Panel
                    : this is Decorator ? FerroForeignBase.Decorator
                    : this is ContentControl ? FerroForeignBase.ContentControl
                    : FerroForeignBase.Control;
                if (hasRender && FerroNative.HasV3)
                {
                    _foreignAdapter = new ForeignControlAdapter(this);
                    var ch = FerroForeignClassBridge.CreateCustomHost(baseKind, _foreignAdapter, hasMeasure, hasArrange, hasRender);
                    if (ch != 0)
                        return ch;
                    _foreignAdapter = null;
                }
                var foreignTypeId = FerroForeignClassBridge.GetOrRegisterType(
                    t, baseKind, hasMeasure, hasArrange, hasRender, hasPointer: false, hasKey: false);
                if (foreignTypeId > 0)
                {
                    var h = FerroNative.Create(foreignTypeId);
                    if (h != 0)
                    {
                        _foreignAdapter = new ForeignControlAdapter(this);
                        FerroForeignClassBridge.AttachInstance(h, _foreignAdapter);
                        return h;
                    }
                }
            }
            return base.CreateNativeFerroHandle();
        }

        private sealed class ForeignControlAdapter(Control owner) : IFerroForeignCallbacks
        {
            public (double Width, double Height)? OnNativeMeasure(double aw, double ah)
            {
                var sz = owner.MeasureOverride(new Size(aw, ah));
                return (sz.Width, sz.Height);
            }
            public (double Width, double Height)? OnNativeArrange(double fw, double fh)
            {
                var sz = owner.ArrangeOverride(new Size(fw, fh));
                return (sz.Width, sz.Height);
            }
            public void OnNativeRender(long drawContext)
            {
                var ctx = FerroDrawingContext.Rent(drawContext);
                try
                {
                    owner.Render(ctx);
                }
                finally
                {
                    FerroDrawingContext.Return(ctx);
                }
            }
        }

        private static (bool IsCustom, bool HasMeasure, bool HasArrange, bool HasRender) InspectCustomOverrides(Type t)
        {
            if (t.Assembly == typeof(Control).Assembly || t.Assembly == typeof(AvaloniaObject).Assembly)
                return default;
            if (typeof(TopLevel).IsAssignableFrom(t))
                return default;
            if (FerroIds.TypeIdByName.ContainsKey(t.Name))
                return default;
            static bool IsUserOverride(MethodInfo? m) =>
                m != null
                && m.DeclaringType != null
                && m.DeclaringType.Assembly != typeof(Control).Assembly
                && m.DeclaringType.Assembly != typeof(AvaloniaObject).Assembly;

            var render = t.GetMethod(nameof(Render), BindingFlags.Public | BindingFlags.Instance);
            bool hasRender = IsUserOverride(render);
            var measure = t.GetMethod("MeasureOverride", BindingFlags.NonPublic | BindingFlags.Instance);
            bool hasMeasure = IsUserOverride(measure);
            var arrange = t.GetMethod("ArrangeOverride", BindingFlags.NonPublic | BindingFlags.Instance);
            bool hasArrange = IsUserOverride(arrange);
            return (hasRender || hasMeasure || hasArrange, hasMeasure, hasArrange, hasRender);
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

        internal override void ApplyTemplateForLayout() => ApplyTemplate();
    }

    public partial class Decorator
    {
        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == ChildProperty)
            {
                if (change.OldValue is Control oldC)
                {
                    LogicalChildren.Remove(oldC);
                    DetachVisualChild(oldC);
                }
                if (change.NewValue is Control newC)
                {
                    LogicalChildren.Add(newC);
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

        protected override Size MeasureOverride(Size availableSize)
            => LayoutHelper.MeasureChild(Child, availableSize, Padding);

        protected override Size ArrangeOverride(Size finalSize)
            => LayoutHelper.ArrangeChild(Child, finalSize, Padding);
    }

    public partial class Border
    {
        protected override Size MeasureOverride(Size availableSize)
            => LayoutHelper.MeasureChild(Child, availableSize, Padding, BorderThickness);

        protected override Size ArrangeOverride(Size finalSize)
            => LayoutHelper.ArrangeChild(Child, finalSize, Padding, BorderThickness);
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
                    LogicalChildren.Remove(oldC);
                    DetachVisualChild(oldC);
                }
                if (change.NewValue is Control newC)
                {
                    LogicalChildren.Add(newC);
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

    public partial class ContentControl
    {
        private ContentPresenter? _presenter;

        public ContentPresenter? Presenter => _presenter;

        protected virtual bool RegisterContentPresenter(ContentPresenter presenter)
        {
            if (presenter != null && presenter.Name == "PART_ContentPresenter")
            {
                _presenter = presenter;
                return true;
            }
            return false;
        }

        private static readonly Templates.IControlTemplate s_defaultTemplate =
            new Templates.FuncControlTemplate<ContentControl>((parent, scope) =>
            {
                var cp = new ContentPresenter
                {
                    Name = "PART_ContentPresenter",
                    [!ContentPresenter.ContentProperty] = new TemplateBinding(ContentProperty),
                    [!ContentPresenter.ContentTemplateProperty] = new TemplateBinding(ContentTemplateProperty),
                };
                scope.Register("PART_ContentPresenter", cp);
                return cp;
            });

        internal override Templates.IControlTemplate? GetDefaultControlTemplate() => s_defaultTemplate;

        protected override void OnApplyTemplate(TemplateAppliedEventArgs e)
        {
            base.OnApplyTemplate(e);
            if (e.NameScope.Find<ContentPresenter>("PART_ContentPresenter") is { } cp)
            {
                if (Content is Control c && VisualChildren.Contains(c) && !ReferenceEquals(c, cp))
                    VisualChildren.Remove(c);
                RegisterContentPresenter(cp);
            }
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == ContentProperty)
            {
                if (change.OldValue is Control oldC)
                {
                    LogicalChildren.Remove(oldC);
                    if (_presenter == null)
                        DetachVisualChild(oldC);
                }
                if (change.NewValue is Control newC)
                {
                    LogicalChildren.Add(newC);
                    if (_presenter == null)
                        AttachVisualChild(newC);
                }
            }
        }
    }

    public partial class Controls
    {
        public Controls() { }
        public Controls(IEnumerable<Control> items) : base(items) { }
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

        private void OnChildrenChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            var ph = FerroHandle;
            var ring = FerroSharedRing.ActiveBatchRing;
            bool useRing = ring != null;

            switch (e.Action)
            {
                case NotifyCollectionChangedAction.Reset:
                {
                    if (_attachedSnapshot != null)
                    {
                        for (int i = 0; i < _attachedSnapshot.Count; i++)
                        {
                            var old = _attachedSnapshot[i];
                            LogicalChildren.Remove(old);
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
                            LogicalChildren.Add(c);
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
                        LogicalChildren.Add(c);
                        AttachVisualChild(c);
                        NativeAttachChild(ph, c, isAppend ? -1 : baseIdx + i, ring, useRing);
                    }
                    return;
                }

                case NotifyCollectionChangedAction.Remove:
                {
                    if (e.OldItems == null) return;
                    foreach (var obj in e.OldItems)
                    {
                        if (obj is not Control c) continue;
                        _attachedSnapshot?.Remove(c);
                        LogicalChildren.Remove(c);
                        DetachVisualChild(c);
                        NativeDetachChild(ph, c, ring, useRing);
                    }
                    return;
                }

                case NotifyCollectionChangedAction.Replace:
                {
                    if (e.OldItems != null)
                    {
                        foreach (var obj in e.OldItems)
                        {
                            if (obj is not Control c) continue;
                            _attachedSnapshot?.Remove(c);
                            LogicalChildren.Remove(c);
                            DetachVisualChild(c);
                            NativeDetachChild(ph, c, ring, useRing);
                        }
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
                            LogicalChildren.Add(c);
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
            GridUnitType.Star => _value == 1 ? "*" : $"{_value.ToString(CultureInfo.InvariantCulture)}*",
            _ => _value.ToString(CultureInfo.InvariantCulture),
        };
        public static bool operator ==(GridLength a, GridLength b) => a.Equals(b);
        public static bool operator !=(GridLength a, GridLength b) => !a.Equals(b);
    }

    public partial class ColumnDefinition
    {
        public ColumnDefinition() { Width = GridLength.Star; }
        public ColumnDefinition(double value, GridUnitType type) { Width = new GridLength(value, type); }
        public ColumnDefinition(GridLength width) { Width = width; }
    }

    public partial class RowDefinition
    {
        public RowDefinition() { Height = GridLength.Star; }
        public RowDefinition(double value, GridUnitType type) { Height = new GridLength(value, type); }
        public RowDefinition(GridLength height) { Height = height; }
    }

    public partial class ColumnDefinitions
    {
        public ColumnDefinitions() { }
        public ColumnDefinitions(string s) { AddRange(GridLength.ParseLengths(s).Select(gl => new ColumnDefinition(gl))); }
        public static ColumnDefinitions Parse(string s) => new(s);
        public override string ToString() => string.Join(",", this.Select(c => c.Width.ToString()));
    }

    public partial class RowDefinitions
    {
        public RowDefinitions() { }
        public RowDefinitions(string s) { AddRange(GridLength.ParseLengths(s).Select(gl => new RowDefinition(gl))); }
        public static RowDefinitions Parse(string s) => new(s);
        public override string ToString() => string.Join(",", this.Select(r => r.Height.ToString()));
    }

    public partial class Grid
    {
        private ColumnDefinitions? _colDefs;
        private RowDefinitions? _rowDefs;

        public ColumnDefinitions ColumnDefinitions
        {
            get => _colDefs ??= CreateColumnDefs();
            set
            {
                if (_colDefs != null) _colDefs.CollectionChanged -= OnColumnDefsChanged;
                _colDefs = value;
                if (_colDefs != null) _colDefs.CollectionChanged += OnColumnDefsChanged;
                SyncGridDefs(isRows: false, value?.ToString());
            }
        }

        public RowDefinitions RowDefinitions
        {
            get => _rowDefs ??= CreateRowDefs();
            set
            {
                if (_rowDefs != null) _rowDefs.CollectionChanged -= OnRowDefsChanged;
                _rowDefs = value;
                if (_rowDefs != null) _rowDefs.CollectionChanged += OnRowDefsChanged;
                SyncGridDefs(isRows: true, value?.ToString());
            }
        }

        private ColumnDefinitions CreateColumnDefs()
        {
            var d = new ColumnDefinitions();
            d.CollectionChanged += OnColumnDefsChanged;
            return d;
        }

        private RowDefinitions CreateRowDefs()
        {
            var d = new RowDefinitions();
            d.CollectionChanged += OnRowDefsChanged;
            return d;
        }

        private void OnColumnDefsChanged(object? sender, NotifyCollectionChangedEventArgs e)
            => SyncGridDefs(isRows: false, _colDefs?.ToString());

        private void OnRowDefsChanged(object? sender, NotifyCollectionChangedEventArgs e)
            => SyncGridDefs(isRows: true, _rowDefs?.ToString());

        private void SyncGridDefs(bool isRows, string? spec)
        {
            var h = FerroHandle;
            if (h == 0 || string.IsNullOrEmpty(spec) || !FerroNative.IsAvailable) return;
            FerroNative.GridSetDefs(h, isRows, spec);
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
        static Button()
        {
            FocusableProperty.OverrideDefaultValue<Button>(true);
        }

        protected virtual void OnClick()
        {
            var args = new RoutedEventArgs(ClickEvent, this);
            RaiseEvent(args);
            var cmd = Command;
            var param = CommandParameter;
            if (!args.Handled && cmd != null && cmd.CanExecute(param))
                cmd.Execute(param);
        }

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
        private bool _inScrollChanged;
        private Size _extent;
        private Size _viewport;
        private double _lastOffsetY;
        private ScrollContentPresenter? _scrollPresenter;
        private ScrollBar? _hScrollBar;
        private ScrollBar? _vScrollBar;
        private bool _syncingOffset;

        protected override void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            if (handle != 0 && FerroNative.IsAvailable && !_nativeScrollHooked)
            {
                _nativeScrollHooked = true;
                FerroNative.ScrollOnChanged(handle, OnNativeScrollChanged);
            }
        }

        private void OnNativeScrollChanged(double dx, double dy, double dex, double dey, double dvx, double dvy)
        {
            if (Math.Abs(dex) > 0.001 || Math.Abs(dey) > 0.001)
                _extent = new Size(Math.Max(0, _extent.Width + dex), Math.Max(0, _extent.Height + dey));
            if (Math.Abs(dvx) > 0.001 || Math.Abs(dvy) > 0.001)
                _viewport = new Size(Math.Max(0, _viewport.Width + dvx), Math.Max(0, _viewport.Height + dvy));

            if (_inScrollChanged) return;
            _inScrollChanged = true;
            try
            {
                var args = new ScrollChangedEventArgs(ScrollChangedEvent, new Vector(dex, dey), new Vector(dx, dy), new Vector(dvx, dvy));
                OnScrollChanged(args);
                RaiseEvent(args);
            }
            finally
            {
                _inScrollChanged = false;
            }
        }

        private static readonly Templates.IControlTemplate s_defaultTemplate =
            new Templates.FuncControlTemplate<ScrollViewer>((control, scope) =>
            {
                var grid = new Grid
                {
                    ColumnDefinitions = new ColumnDefinitions
                    {
                        new ColumnDefinition(1, GridUnitType.Star),
                        new ColumnDefinition(GridLength.Auto),
                    },
                    RowDefinitions = new RowDefinitions
                    {
                        new RowDefinition(1, GridUnitType.Star),
                        new RowDefinition(GridLength.Auto),
                    },
                };

                var presenter = new ScrollContentPresenter
                {
                    Name = "PART_ContentPresenter",
                    [!ContentPresenter.ContentProperty] = new TemplateBinding(ContentProperty),
                    [!ContentPresenter.ContentTemplateProperty] = new TemplateBinding(ContentTemplateProperty),
                };
                scope.Register("PART_ContentPresenter", presenter);

                var hBar = new ScrollBar
                {
                    Name = "PART_HorizontalScrollBar",
                    Orientation = Orientation.Horizontal,
                };
                Grid.SetRow(hBar, 1);
                scope.Register("PART_HorizontalScrollBar", hBar);

                var vBar = new ScrollBar
                {
                    Name = "PART_VerticalScrollBar",
                    Orientation = Orientation.Vertical,
                };
                Grid.SetColumn(vBar, 1);
                scope.Register("PART_VerticalScrollBar", vBar);

                grid.Children.Add(presenter);
                grid.Children.Add(hBar);
                grid.Children.Add(vBar);
                return grid;
            });

        internal override Templates.IControlTemplate? GetDefaultControlTemplate() => s_defaultTemplate;

        protected override void OnApplyTemplate(TemplateAppliedEventArgs e)
        {
            base.OnApplyTemplate(e);
            _hScrollBar = e.NameScope.Find<ScrollBar>("PART_HorizontalScrollBar")
                ?? e.NameScope.Find<ScrollBar>("horizontalScrollBar");
            _vScrollBar = e.NameScope.Find<ScrollBar>("PART_VerticalScrollBar")
                ?? e.NameScope.Find<ScrollBar>("verticalScrollBar");
            if (_scrollPresenter == null && e.NameScope.Find<ScrollContentPresenter>("PART_ContentPresenter") is { } scp)
                RegisterContentPresenter(scp);
            if (_scrollPresenter != null)
            {
                SyncScrollCapabilitiesToPresenter(_scrollPresenter);
                _scrollPresenter.SetOffsetFromOwner(Offset);
            }
            UpdateScrollBars();
        }

        protected override bool RegisterContentPresenter(ContentPresenter presenter)
        {
            if (base.RegisterContentPresenter(presenter))
            {
                if (presenter is ScrollContentPresenter scp)
                {
                    _scrollPresenter = scp;
                    if (!scp.IsSet(ContentPresenter.ContentProperty))
                        scp.Bind(ContentPresenter.ContentProperty, new TemplateBinding(ContentProperty));
                    if (!scp.IsSet(ContentPresenter.ContentTemplateProperty))
                        scp.Bind(ContentPresenter.ContentTemplateProperty, new TemplateBinding(ContentTemplateProperty));
                    SyncScrollCapabilitiesToPresenter(scp);
                    scp.SetOffsetFromOwner(Offset);
                }
                return true;
            }
            return false;
        }

        internal void SyncScrollCapabilitiesToPresenter(ScrollContentPresenter scp)
        {
            bool canH = CanHorizontallyScroll;
            bool canV = CanVerticallyScroll;
            if (scp.CanHorizontallyScroll != canH) scp.CanHorizontallyScroll = canH;
            if (scp.CanVerticallyScroll != canV) scp.CanVerticallyScroll = canV;
        }

        internal void SyncFromPresenter(Size extent, Size viewport, Vector offset)
        {
            var oldExtent = _extent;
            var oldViewport = _viewport;
            if (oldExtent != extent)
            {
                _extent = extent;
                SetDirectStoreValue(ExtentProperty, extent);
                RaisePropertyChanged(ExtentProperty, oldExtent, extent);
            }
            if (oldViewport != viewport)
            {
                _viewport = viewport;
                SetDirectStoreValue(ViewportProperty, viewport);
                RaisePropertyChanged(ViewportProperty, oldViewport, viewport);
            }
            SyncOffsetFromPresenter(offset);
            UpdateScrollBars();
        }

        internal void SyncOffsetFromPresenter(Vector offset)
        {
            if (_syncingOffset) return;
            _syncingOffset = true;
            try
            {
                if (Offset != offset)
                    Offset = offset;
            }
            finally
            {
                _syncingOffset = false;
            }
        }

        private void UpdateScrollBars()
        {
            bool changed = false;
            if (_hScrollBar != null)
            {
                bool showH = HorizontalScrollBarVisibility switch
                {
                    ScrollBarVisibility.Visible => true,
                    ScrollBarVisibility.Auto => _extent.Width > _viewport.Width + 0.001,
                    _ => false,
                };
                if (_hScrollBar.IsVisible != showH)
                {
                    _hScrollBar.IsVisible = showH;
                    changed = true;
                }
            }
            if (_vScrollBar != null)
            {
                bool showV = VerticalScrollBarVisibility switch
                {
                    ScrollBarVisibility.Visible => true,
                    ScrollBarVisibility.Auto => _extent.Height > _viewport.Height + 0.001,
                    _ => false,
                };
                if (_vScrollBar.IsVisible != showV)
                {
                    _vScrollBar.IsVisible = showV;
                    changed = true;
                }
            }
            if (changed)
                InvalidateMeasure();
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

        internal double GetEffectiveViewportHeight()
        {
            var b = Bounds;
            if (b.Height > 0) return b.Height;
            if (!double.IsNaN(Height) && Height > 0) return Height;
            if (_viewport.Height > 0) return _viewport.Height;
            return 760.0;
        }

        internal void NotifyManagedExtentChanged(double deltaY)
        {
            if (Math.Abs(deltaY) < 0.001 || _inScrollChanged) return;
            _extent = new Size(_extent.Width, Math.Max(0, _extent.Height + deltaY));
            _inScrollChanged = true;
            try
            {
                var args = new ScrollChangedEventArgs(ScrollChangedEvent, new Vector(0, deltaY), default, default);
                OnScrollChanged(args);
                RaiseEvent(args);
            }
            finally
            {
                _inScrollChanged = false;
            }
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == ContentProperty)
            {
                if (change.OldValue is ItemsControl oldIc) oldIc.HostScrollViewer = null;
                if (change.NewValue is ItemsControl newIc)
                {
                    newIc.HostScrollViewer = this;
                    newIc.UpdateVirtualizationViewport(_lastOffsetY, GetEffectiveViewportHeight());
                }
            }
            else if (change.Property == OffsetProperty && change.NewValue is Vector off)
            {
                _lastOffsetY = off.Y;
                if (!_syncingOffset)
                    _scrollPresenter?.SetOffsetFromOwner(off);
                InvalidateArrange();
                if (Content is ItemsControl ic)
                    ic.UpdateVirtualizationViewport(off.Y, GetEffectiveViewportHeight());
            }
            else if (change.Property == HorizontalScrollBarVisibilityProperty || change.Property == VerticalScrollBarVisibilityProperty)
            {
                if (_scrollPresenter != null)
                    SyncScrollCapabilitiesToPresenter(_scrollPresenter);
                UpdateScrollBars();
            }
        }

        public void ScrollToEnd()
        {
            if (Content is ItemsControl ic && !ic.IsTailRealized)
                ic.ScrollToEndViewport(GetEffectiveViewportHeight());
            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable)
                FerroNative.ScrollToEnd(h);
        }

        public void ScrollToHome()
        {
            Offset = default;
        }

        public Size Extent => _extent;
        public Size Viewport => _viewport;
    }

    public partial class ItemsControl
    {
        private static readonly object s_defaultRecycleKey = new();
        private ItemCollection? _items;
        private IList? _sourceList;
        private INotifyCollectionChanged? _sourceNotify;

        // Pure ItemsControl virtualization host: native Border -> native StackPanel [TopSpacer, ...Realized..., BottomSpacer]
        private bool _isVirtualHost;
        private ulong _hostStackHandle;
        private ulong _topSpacerHandle;
        private ulong _bottomSpacerHandle;
        private double _topSpacerHeight;
        private double _bottomSpacerHeight;
        private double _estimatedItemHeight = 64.0;
        private bool _hasMeasuredHeight;
        private int _firstRealized = -1;
        private int _lastRealized = -1;
        private double _lastScrollY;
        private double _lastViewportH = 760.0;

        private readonly Dictionary<int, (Control Container, object RecycleKey)> _realized = new();
        private readonly Dictionary<object, Stack<Control>> _recyclePool = new();
        private readonly Dictionary<int, double> _knownHeights = new();

        internal ScrollViewer? HostScrollViewer { get; set; }

        protected static object DefaultRecycleKey => s_defaultRecycleKey;

        ~ItemsControl()
        {
            if (_topSpacerHandle != 0) FerroHandleRegistry.ScheduleRelease(_topSpacerHandle);
            if (_bottomSpacerHandle != 0) FerroHandleRegistry.ScheduleRelease(_bottomSpacerHandle);
            if (_hostStackHandle != 0) FerroHandleRegistry.ScheduleRelease(_hostStackHandle);
        }

        protected override ulong CreateNativeFerroHandle()
        {
            if (!FerroNative.IsAvailable) return 0;
            // Pure ItemsControl & user subclasses (like Gauntlet Rows, Patchwork TileRows, Chat Blocks)
            // use a native Border (for Padding/Background) wrapping a native StackPanel so managed
            // container virtualization & recycling map 1:1 to FerroUI's native layout & rendering tree!
            // Built-in subclasses (ListBox, ComboBox, TabControl, Menu, TreeView) keep their own native type.
            if (FerroTypeId == FerroIds.Types.ItemsControl)
            {
                FerroNative.EnsureUiInitialized();
                var borderH = FerroNative.Create(FerroIds.Types.Border);
                var stackH = FerroNative.Create(FerroIds.Types.StackPanel);
                var topH = FerroNative.Create(FerroIds.Types.Border);
                var botH = FerroNative.Create(FerroIds.Types.Border);
                if (borderH != 0 && stackH != 0 && topH != 0 && botH != 0)
                {
                    _isVirtualHost = true;
                    _hostStackHandle = stackH;
                    _topSpacerHandle = topH;
                    _bottomSpacerHandle = botH;
                    FerroNative.SetF64(topH, FerroIds.Properties.Height, 0.0);
                    FerroNative.SetF64(botH, FerroIds.Properties.Height, 0.0);
                    FerroNative.AddChild(stackH, topH);
                    FerroNative.AddChild(stackH, botH);
                    FerroNative.SetHandle(borderH, FerroIds.Properties.Child, stackH);
                    return borderH;
                }
            }
            return base.CreateNativeFerroHandle();
        }

        public ItemCollection Items => _items ??= CreateItems();

        public int ItemCount => _sourceList != null ? _sourceList.Count : (_items?.Count ?? 0);

        private ItemCollection CreateItems()
        {
            var ic = new ItemCollection();
            ic.CollectionChanged += OnItemsCollectionChanged;
            return ic;
        }

        protected internal virtual bool NeedsContainerOverride(object? item, int index, out object? recycleKey)
        {
            recycleKey = s_defaultRecycleKey;
            return item is not Control;
        }

        protected internal virtual Control CreateContainerForItemOverride(object? item, int index, object? recycleKey)
        {
            return new ContentPresenter();
        }

        protected internal virtual void PrepareContainerForItemOverride(Control container, object? item, int index)
        {
            if (!ReferenceEquals(container, item) && item is not Control)
                container.DataContext = item;
            if (container is ContentPresenter cp)
                cp.Content = item;
            else if (container is ContentControl cc && item is not Control)
                cc.Content = item;
        }

        protected internal virtual void ClearContainerForItemOverride(Control container) { }

        public Control? ContainerFromIndex(int index)
        {
            if (_presenter?.Panel is VirtualizingPanel vp && vp.UsesCustomVirtualization)
                return vp.ContainerFromIndex(index);
            if (_presenter?.Panel is { } panel && index >= 0 && index < panel.Children.Count)
                return panel.Children[index];
            return _realized.TryGetValue(index, out var entry) ? entry.Container : null;
        }

        public Control? ContainerFromItem(object item)
        {
            if (_presenter?.Panel is VirtualizingPanel vp && vp.UsesCustomVirtualization)
            {
                int idx = ItemsView.IndexOf(item);
                return idx >= 0 ? vp.ContainerFromIndex(idx) : null;
            }
            if (_presenter?.Panel is { } panel)
            {
                int idx = ItemsView.IndexOf(item);
                if (idx >= 0 && idx < panel.Children.Count)
                    return panel.Children[idx];
            }
            foreach (var kv in _realized)
            {
                if (_sourceList != null && kv.Key < _sourceList.Count && Equals(_sourceList[kv.Key], item))
                    return kv.Value.Container;
            }
            return null;
        }

        public int IndexFromContainer(Control container)
        {
            if (_presenter?.Panel is VirtualizingPanel vp && vp.UsesCustomVirtualization)
                return vp.IndexFromContainer(container);
            if (_presenter?.Panel is { } panel)
            {
                int idx = panel.Children.IndexOf(container);
                if (idx >= 0) return idx;
            }
            foreach (var kv in _realized)
                if (ReferenceEquals(kv.Value.Container, container)) return kv.Key;
            return -1;
        }

        public object? ItemFromContainer(Control container)
        {
            var idx = IndexFromContainer(container);
            if (idx >= 0 && idx < ItemsView.Count)
                return ItemsView[idx];
            return idx >= 0 && _sourceList != null && idx < _sourceList.Count ? _sourceList[idx] : null;
        }

        public IEnumerable<Control> GetRealizedContainers()
        {
            if (_presenter?.Panel is VirtualizingPanel vp && vp.UsesCustomVirtualization)
                return vp.GetRealizedContainers() ?? Array.Empty<Control>();
            return _presenter?.Panel != null ? _presenter.Panel.Children : _realized.Values.Select(v => v.Container);
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == ItemsSourceProperty)
            {
                AttachItemsSource(change.NewValue as IEnumerable);
                Presenter?.NotifyOwnerItemsChanged();
            }
        }

        protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnAttachedToVisualTree(e);
            if (_isVirtualHost && _sourceList != null && _sourceList.Count > 0)
            {
                var vh = HostScrollViewer?.GetEffectiveViewportHeight() ?? _lastViewportH;
                UpdateVirtualizationViewport(_lastScrollY, vh);
            }
        }

        private void AttachItemsSource(IEnumerable? source)
        {
            if (_sourceNotify != null)
            {
                _sourceNotify.CollectionChanged -= OnSourceCollectionChanged;
                _sourceNotify = null;
            }
            RecycleAllRealized();
            _knownHeights.Clear();
            _hasMeasuredHeight = false;

            if (source == null)
            {
                _sourceList = null;
                UpdateSpacers(0, 0);
                return;
            }

            if (source is IList list)
            {
                _sourceList = list;
            }
            else
            {
                var copy = new List<object?>();
                foreach (var it in source) copy.Add(it);
                _sourceList = copy;
            }

            if (source is INotifyCollectionChanged ncc)
            {
                _sourceNotify = ncc;
                ncc.CollectionChanged += OnSourceCollectionChanged;
            }

            if (_isVirtualHost && _sourceList.Count > 0)
            {
                var vh = HostScrollViewer?.GetEffectiveViewportHeight() ?? _lastViewportH;
                UpdateVirtualizationViewport(_lastScrollY, vh);
            }
        }

        private void OnSourceCollectionChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            if (!_isVirtualHost || _sourceList == null) return;
            int count = _sourceList.Count;
            if (e.Action == NotifyCollectionChangedAction.Add && e.NewItems != null && e.NewItems.Count > 0)
            {
                int added = e.NewItems.Count;
                int startIdx = e.NewStartingIndex >= 0 ? e.NewStartingIndex : count - added;
                // Keep a sliding realized tail window (up to 28 containers) so Chat streams smoothly and recycles!
                int maxWindow = 28;
                int targetLast = count - 1;
                int targetFirst = Math.Max(0, targetLast - maxWindow + 1);
                if (_firstRealized < 0)
                {
                    RealizeRange(targetFirst, targetLast);
                }
                else
                {
                    // Recycle oldest head items if window exceeded maxWindow
                    while (_firstRealized < targetFirst && _firstRealized <= _lastRealized)
                    {
                        _firstRealizedTop += GetItemHeight(_firstRealized);
                        RecycleIndex(_firstRealized, fromFront: true);
                        _firstRealized++;
                    }
                    // Append new tail items
                    for (int i = Math.Max(startIdx, _lastRealized + 1); i <= targetLast; i++)
                    {
                        RealizeAndInsert(i, atEnd: true);
                        _lastRealized = i;
                    }
                    if (_firstRealized > _lastRealized) { _firstRealized = targetFirst; _lastRealized = targetLast; }
                    RecalculateSpacers();
                }
                HostScrollViewer?.NotifyManagedExtentChanged(added * _estimatedItemHeight);
                return;
            }

            // General fallback: refresh viewport
            var vh = HostScrollViewer?.GetEffectiveViewportHeight() ?? _lastViewportH;
            UpdateVirtualizationViewport(_lastScrollY, vh);
        }

        /// <summary>Where the first realized row starts, in the content of the scroll viewer.</summary>
        private double _firstRealizedTop;

        private double GetItemHeight(int index)
            => _knownHeights.TryGetValue(index, out var h) && h > 0 ? h : _estimatedItemHeight;

        private void SampleRealizedHeights()
        {
            if (_realized.Count == 0 || !FerroNative.IsAvailable) return;
            double sum = 0;
            int measured = 0;
            foreach (var kv in _realized)
            {
                var ch = kv.Value.Container.FerroHandle;
                if (ch == 0) continue;
                // The height the panel gives the row: its margin is in it, rounded as the layout rounds it.
                var (_, total) = FerroBackendHost.GetElementDesiredSize(ch);
                if (total > 0.5)
                {
                    _knownHeights[kv.Key] = total;
                    sum += total;
                    measured++;
                }
            }
            if (measured > 0)
            {
                _estimatedItemHeight = Math.Max(4.0, sum / measured);
                _hasMeasuredHeight = true;
            }
        }

        internal void UpdateVirtualizationViewport(double scrollY, double viewportH)
        {
            if (!_isVirtualHost || _sourceList == null) return;
            _lastScrollY = Math.Max(0, scrollY);
            if (viewportH > 10) _lastViewportH = viewportH;

            int count = _sourceList.Count;
            if (count == 0)
            {
                RecycleAllRealized();
                UpdateSpacers(0, 0);
                return;
            }

            if (_sourceList[0] is Control)
            {
                RealizeRange(0, count - 1);
                return;
            }

            SampleRealizedHeights();

            // The first row keeps the place it has: the rows above and below it are placed from there by their own
            // heights. A place worked out from an average height would move with the average, from frame to frame.
            double itemH = Math.Max(4.0, _estimatedItemHeight);
            double viewTop = _lastScrollY;
            double viewBottom = _lastScrollY + _lastViewportH;
            int first = _firstRealized;
            double top = _firstRealizedTop;
            double realizedBottom = top;
            for (int i = first; i >= 0 && i <= _lastRealized; i++)
                realizedBottom += GetItemHeight(i);
            if (first < 0 || first >= count || viewTop > realizedBottom + _lastViewportH || viewTop < top - _lastViewportH)
            {
                // Nothing realized near the viewport: the place of the row is an estimate, as whole as its height is.
                first = Math.Clamp((int)Math.Floor(viewTop / itemH), 0, count - 1);
                top = Math.Round(first * itemH);
            }
            while (first > 0 && top > viewTop)
            {
                first--;
                top -= GetItemHeight(first);
            }
            while (first < count - 1 && top + GetItemHeight(first) <= viewTop)
            {
                top += GetItemHeight(first);
                first++;
            }
            if (first == 0) top = 0;

            // One row more than the heights ask for: a row that was not laid out yet may be lower than the estimate.
            int last = first;
            double bottom = top + GetItemHeight(first);
            while (last < count - 1 && bottom < viewBottom)
            {
                last++;
                bottom += GetItemHeight(last);
            }
            int newFirst = first;
            int newLast = Math.Min(count - 1, _hasMeasuredHeight ? last + 1 : Math.Max(last, first + 11));
            _firstRealizedTop = Math.Max(0, top);

            RealizeRange(newFirst, newLast);
        }

        internal bool IsTailRealized =>
            _sourceList != null && _sourceList.Count > 0 && _lastRealized >= _sourceList.Count - 1;

        internal void ScrollToEndViewport(double viewportH)
        {
            if (!_isVirtualHost || _sourceList == null || _sourceList.Count == 0) return;
            if (IsTailRealized) return;
            if (viewportH > 10) _lastViewportH = viewportH;
            SampleRealizedHeights();
            int count = _sourceList.Count;
            int visibleCount = Math.Clamp((int)Math.Ceiling(_lastViewportH / Math.Max(8.0, _estimatedItemHeight)) + 4, 8, 28);
            int newLast = count - 1;
            int newFirst = Math.Max(0, newLast - visibleCount + 1);
            if (newFirst >= _firstRealized && _firstRealized >= 0 && newFirst <= _lastRealized + 1)
            {
                for (int i = _firstRealized; i < newFirst; i++)
                    _firstRealizedTop += GetItemHeight(i);
            }
            else
            {
                _firstRealizedTop = Math.Round(newFirst * Math.Max(4.0, _estimatedItemHeight));
            }
            RealizeRange(newFirst, newLast);
        }

        private void RealizeRange(int newFirst, int newLast)
        {
            if (_firstRealized == newFirst && _lastRealized == newLast && _realized.Count > 0)
            {
                RecalculateSpacers();
                return;
            }

            // If disjoint or empty, recycle everything and build fresh from pool
            if (_realized.Count == 0 || newLast < _firstRealized || newFirst > _lastRealized)
            {
                RecycleAllRealized();
                _firstRealized = newFirst;
                _lastRealized = newLast;
                for (int i = newFirst; i <= newLast; i++)
                    RealizeAndInsert(i, atEnd: true);
                RecalculateSpacers();
                return;
            }

            // Recycle off-screen top containers
            while (_firstRealized < newFirst)
            {
                RecycleIndex(_firstRealized, fromFront: true);
                _firstRealized++;
            }
            // Recycle off-screen bottom containers
            while (_lastRealized > newLast)
            {
                RecycleIndex(_lastRealized, fromFront: false);
                _lastRealized--;
            }
            // Prepend newly visible top containers
            while (_firstRealized > newFirst)
            {
                _firstRealized--;
                RealizeAndInsert(_firstRealized, atEnd: false);
            }
            // Append newly visible bottom containers
            while (_lastRealized < newLast)
            {
                _lastRealized++;
                RealizeAndInsert(_lastRealized, atEnd: true);
            }

            RecalculateSpacers();
        }

        private void RealizeAndInsert(int index, bool atEnd)
        {
            if (_sourceList == null || index < 0 || index >= _sourceList.Count) return;
            var item = _sourceList[index];
            Control container;
            object recycleKey;
            if (NeedsContainerOverride(item, index, out var key))
            {
                recycleKey = key ?? s_defaultRecycleKey;
                if (_recyclePool.TryGetValue(recycleKey, out var stack) && stack.Count > 0)
                {
                    container = stack.Pop();
                }
                else
                {
                    container = CreateContainerForItemOverride(item, index, key);
                }
                PrepareContainerForItemOverride(container, item, index);
            }
            else
            {
                recycleKey = item is Control ? s_ownControlRecycleKey : s_defaultRecycleKey;
                container = item as Control ?? new ContentPresenter { Content = item };
            }

            _realized[index] = (container, recycleKey);
            LogicalChildren.Add(container);
            AttachVisualChild(container);

            if (_hostStackHandle != 0 && container.FerroHandle != 0 && FerroNative.IsAvailable)
            {
                // StackPanel layout: [0: TopSpacer, 1..N: realized containers, N+1: BottomSpacer]
                int insertPos = atEnd ? _realized.Count : 1;
                Panel.NativeAttachChild(_hostStackHandle, container, insertPos, null, false);
            }
        }

        private static readonly object s_ownControlRecycleKey = new();

        private void RecycleIndex(int index, bool fromFront)
        {
            if (!_realized.Remove(index, out var entry)) return;
            var (container, recycleKey) = entry;
            ClearContainerForItemOverride(container);
            LogicalChildren.Remove(container);
            DetachVisualChild(container);
            Panel.NativeDetachChild(_hostStackHandle, container, null, false);

            if (ReferenceEquals(recycleKey, s_ownControlRecycleKey))
                return;

            if (!_recyclePool.TryGetValue(recycleKey, out var stack))
            {
                stack = new Stack<Control>(8);
                _recyclePool[recycleKey] = stack;
            }
            if (stack.Count < 64)
                stack.Push(container);
        }

        private void RecycleAllRealized()
        {
            if (_realized.Count == 0) return;
            foreach (var kv in _realized)
            {
                var (container, recycleKey) = kv.Value;
                ClearContainerForItemOverride(container);
                LogicalChildren.Remove(container);
                DetachVisualChild(container);
                Panel.NativeDetachChild(_hostStackHandle, container, null, false);
                if (ReferenceEquals(recycleKey, s_ownControlRecycleKey))
                    continue;
                if (!_recyclePool.TryGetValue(recycleKey, out var stack))
                {
                    stack = new Stack<Control>(8);
                    _recyclePool[recycleKey] = stack;
                }
                if (stack.Count < 64)
                    stack.Push(container);
            }
            _realized.Clear();
            _firstRealized = -1;
            _lastRealized = -1;
        }

        private void RecalculateSpacers()
        {
            if (_sourceList == null || _firstRealized < 0)
            {
                UpdateSpacers(0, 0);
                return;
            }
            int count = _sourceList.Count;
            double itemH = Math.Max(4.0, _estimatedItemHeight);
            double topH = _firstRealizedTop;
            int remainingBelow = Math.Max(0, count - 1 - _lastRealized);
            double botH = remainingBelow * itemH;
            UpdateSpacers(topH, botH);
        }

        private void UpdateSpacers(double topH, double botH)
        {
            if (!_isVirtualHost || !FerroNative.IsAvailable) return;
            if (Math.Abs(topH - _topSpacerHeight) > 0.25 && _topSpacerHandle != 0)
            {
                _topSpacerHeight = topH;
                FerroNative.SetF64(_topSpacerHandle, FerroIds.Properties.Height, topH);
            }
            if (Math.Abs(botH - _bottomSpacerHeight) > 0.25 && _bottomSpacerHandle != 0)
            {
                _bottomSpacerHeight = botH;
                FerroNative.SetF64(_bottomSpacerHandle, FerroIds.Properties.Height, botH);
            }
        }

        private List<Control>? _attachedItemControls;

        private void OnItemsCollectionChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            var fh = FerroHandle;
            var ph = _isVirtualHost ? _hostStackHandle : fh;
            if (e.Action == NotifyCollectionChangedAction.Reset)
            {
                if (_attachedItemControls != null)
                {
                    for (int i = 0; i < _attachedItemControls.Count; i++)
                    {
                        var oldC = _attachedItemControls[i];
                        LogicalChildren.Remove(oldC);
                        DetachVisualChild(oldC);
                        if (ph != 0 && oldC.FerroHandle != 0 && FerroNative.IsAvailable)
                            Panel.NativeDetachChild(ph, oldC, null, false);
                    }
                    _attachedItemControls.Clear();
                }
                if (_items != null && _items.Count > 0)
                {
                    _attachedItemControls ??= new List<Control>(_items.Count);
                    for (int i = 0; i < _items.Count; i++)
                    {
                        if (_items[i] is Control c && !_attachedItemControls.Contains(c))
                        {
                            _attachedItemControls.Add(c);
                            LogicalChildren.Add(c);
                            AttachVisualChild(c);
                            Panel.NativeAttachChild(ph, c, _isVirtualHost ? Math.Max(1, _attachedItemControls.Count) : -1, null, false);
                        }
                    }
                }
                InvalidateMeasure();
                return;
            }

            if (e.OldItems != null)
            {
                foreach (var obj in e.OldItems)
                {
                    if (obj is Control c)
                    {
                        _attachedItemControls?.Remove(c);
                        LogicalChildren.Remove(c);
                        DetachVisualChild(c);
                        Panel.NativeDetachChild(ph, c, null, false);
                    }
                }
            }
            if (e.NewItems != null)
            {
                _attachedItemControls ??= new List<Control>();
                foreach (var obj in e.NewItems)
                {
                    if (obj is Control c && !_attachedItemControls.Contains(c))
                    {
                        _attachedItemControls.Add(c);
                        LogicalChildren.Add(c);
                        AttachVisualChild(c);
                        Panel.NativeAttachChild(ph, c, _isVirtualHost ? Math.Max(1, _attachedItemControls.Count) : -1, null, false);
                    }
                }
            }
            InvalidateMeasure();
        }
    }

    public partial class ItemCollection
    {
        private readonly AvaloniaList<object?> _list = new();

        internal ItemCollection()
        {
            SetSource(_list);
        }

        public new int Count => _list.Count;
        public object? this[int index] { get => _list[index]; set => _list[index] = value; }
        public int Add(object? value) { _list.Add(value); return _list.Count - 1; }
        public void Clear() => _list.Clear();
        public bool Contains(object? value) => _list.Contains(value);
        public int IndexOf(object? value) => _list.IndexOf(value);
        public void Insert(int index, object? value) => _list.Insert(index, value);
        public bool Remove(object? value) => _list.Remove(value);
        public void RemoveAt(int index) => _list.RemoveAt(index);
        public IEnumerator GetEnumerator() => _list.GetEnumerator();
        public event NotifyCollectionChangedEventHandler? CollectionChanged
        {
            add => _list.CollectionChanged += value;
            remove => _list.CollectionChanged -= value;
        }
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

        public TopLevel(Avalonia.Platform.ITopLevelImpl? impl)
        {
            _platformImpl = impl;
            if (impl != null && this is not WindowBase)
                AttachAsVisualRoot();
        }

        public Avalonia.Platform.ITopLevelImpl? PlatformImpl => _platformImpl;
        public Avalonia.Controls.Platform.IInputPane? InputPane => _platformImpl?.TryGetFeature(typeof(Avalonia.Controls.Platform.IInputPane)) as Avalonia.Controls.Platform.IInputPane;

        double Avalonia.Layout.ILayoutRoot.LayoutScaling => RenderScaling;
        Avalonia.Layout.ILayoutManager Avalonia.Layout.ILayoutRoot.LayoutManager => LayoutManager;
        Avalonia.Layout.Layoutable? Avalonia.Layout.ILayoutRoot.RootVisual => this;

        internal override Avalonia.Input.FocusManager? GetLocalFocusManager() => _focusManager ??= new Avalonia.Input.FocusManager();
        public Avalonia.Input.IFocusManager FocusManager => GetLocalFocusManager()!;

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
            ScalingChanged?.Invoke(this, EventArgs.Empty);
            foreach (var p in _openedPopups.ToArray())
                p.UpdatePositionAndScaling();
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
        static Window()
        {
            IsVisibleProperty.OverrideDefaultValue<Window>(false);
        }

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
                foreach (var p in _openedPopups.ToArray())
                    p.UpdatePositionAndScaling();
            }
        }

        internal void PrepareForDisplay(bool showWindowNow)
        {
            IsShown = true;
            if (showWindowNow)
                SetCurrentValue(IsVisibleProperty, true);
            double w = Width;
            double hgt = Height;
            if (SizeToContent != SizeToContent.Manual && Content is Layoutable contentLay)
            {
                if (SizeToContent is SizeToContent.Width or SizeToContent.WidthAndHeight)
                {
                    if (!double.IsNaN(contentLay.Width) && contentLay.Width > 0) w = contentLay.Width;
                }
                if (SizeToContent is SizeToContent.Height or SizeToContent.WidthAndHeight)
                {
                    if (!double.IsNaN(contentLay.Height) && contentLay.Height > 0) hgt = contentLay.Height;
                }
            }
            if (double.IsNaN(w) || w <= 0) w = 800;
            if (double.IsNaN(hgt) || hgt <= 0) hgt = 600;
            ClientSize = new Size(w, hgt);
            Bounds = new Rect(0, 0, w, hgt);

            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable)
            {
                FerroSharedRing.GetOrInit().Flush();
                if (showWindowNow)
                    FerroBackendHost.ShowWindow(h);
                FerroBackendHost.LayoutWindow(h, w, hgt);
            }
            // Attach visual root AFTER initial measure/arrange so OnAttachedToVisualTree sees valid Bounds
            // and can schedule RequestAnimationFrame(OnFrame).
            AttachAsVisualRoot();
            if (showWindowNow || !FerroNative.IsAvailable || FerroBackendHost.ActiveWindowing == FerroWindowingBackend.Headless)
            {
                ApplyStylingAndTemplatesRecursive(this);
                LayoutManager.ExecuteInitialLayoutPass();
                if (SizeToContent != SizeToContent.Manual && DesiredSize.Width > 0 && DesiredSize.Height > 0)
                    ClientSize = DesiredSize;
            }
            MarkLoaded();
            RaiseOpened();
        }

        private static void ApplyStylingAndTemplatesRecursive(Visual root)
        {
            if (root is StyledElement se)
                se.ApplyStyling();
            if (root is TemplatedControl tc)
                tc.ApplyTemplate();
            var children = root.VisualChildren;
            for (int i = 0; i < children.Count; i++)
                ApplyStylingAndTemplatesRecursive(children[i]);
            if (root is ContentControl cc && cc.Content is Visual cv && !children.Contains(cv))
                ApplyStylingAndTemplatesRecursive(cv);
        }

        protected override void OnApplyTemplate(TemplateAppliedEventArgs e)
        {
            base.OnApplyTemplate(e);
            AttachAsVisualRoot();
        }

        public override void Show() => PrepareForDisplay(showWindowNow: true);

        public void Close()
        {
            IsShown = false;
            foreach (var p in _openedPopups.ToArray())
                p.Close();
            DetachAsVisualRoot();
            RaiseClosed();
            if (FerroNative.IsAvailable)
                FerroBackendHost.StopDesktopLoop();
        }

        public override void Hide()
        {
            IsShown = false;
        }

        public void UpdateLayout()
        {
            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable)
            {
                FerroSharedRing.GetOrInit().Flush();
                double w = double.IsNaN(Width) || Width <= 0 ? ClientSize.Width : Width;
                double hgt = double.IsNaN(Height) || Height <= 0 ? ClientSize.Height : Height;
                if (w <= 0) w = 800;
                if (hgt <= 0) hgt = 600;
                FerroBackendHost.LayoutWindow(h, w, hgt);
            }
        }
    }

    public partial class TextBlock
    {
        private InlineCollection? _inlines;

        public TextBlock() { }

        public InlineCollection? Inlines
        {
            get => _inlines ??= CreateInlines();
            set
            {
                if (_inlines != null) _inlines.Owner = null;
                _inlines = value;
                if (_inlines != null)
                {
                    _inlines.Owner = this;
                    foreach (var inl in _inlines) inl.OwnerTextBlock = this;
                }
                SetDirectStoreValue(InlinesProperty, value);
                SyncInlinesToNative();
            }
        }

        private InlineCollection CreateInlines()
        {
            var col = new InlineCollection { Owner = this };
            SetDirectStoreValue(InlinesProperty, col);
            return col;
        }

        internal void SyncInlinesToNative()
        {
            var h = FerroHandle;
            if (h == 0 || !FerroNative.IsAvailable) return;
            var col = _inlines;
            if (col == null || col.Count == 0)
            {
                FerroNative.TextBlockSetInlines(h, ReadOnlySpan<ulong>.Empty);
                return;
            }
            int n = col.Count;
            Span<ulong> handles = n <= 64 ? stackalloc ulong[n] : new ulong[n];
            int count = 0;
            for (int i = 0; i < n; i++)
            {
                var inl = col[i];
                inl.OwnerTextBlock = this;
                var ih = inl.FerroHandle;
                if (ih != 0) handles[count++] = ih;
            }
            FerroNative.TextBlockSetInlines(h, handles[..count]);
        }

        internal void NotifyInlineMutated()
        {
            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable)
            {
                FerroNative.InvalidateMeasure(h);
                FerroNative.InvalidateVisual(h);
            }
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

    public abstract partial class Inline
    {
        internal TextBlock? OwnerTextBlock { get; set; }
    }

    public partial class InlineCollection
    {
        internal TextBlock? Owner { get; set; }

        public InlineCollection()
        {
            CollectionChanged += OnInlinesChanged;
        }

        private void OnInlinesChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            if (e.OldItems != null)
                foreach (var o in e.OldItems)
                    if (o is Inline inl) inl.OwnerTextBlock = null;
            if (e.NewItems != null)
                foreach (var o in e.NewItems)
                    if (o is Inline inl) inl.OwnerTextBlock = Owner;
            Owner?.SyncInlinesToNative();
        }
    }

    public partial class Run
    {
        public Run() { }
        public Run(string? text) { Text = text!; }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (OwnerTextBlock != null && (change.Property == TextProperty || change.Property == ForegroundProperty || change.Property == FontWeightProperty || change.Property == FontSizeProperty))
                OwnerTextBlock.NotifyInlineMutated();
        }
    }
}

namespace Avalonia.Controls.Shapes
{
    public partial class Path
    {
        internal override int GetPathStrokeLineCap() => (int)StrokeLineCap;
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

    public partial class TemplatedControl
    {
        private bool _templateApplied;
        private Templates.IControlTemplate? _appliedTemplate;
        private Control? _templateChild;

        internal virtual Templates.IControlTemplate? GetDefaultControlTemplate() => null;

        public sealed override void ApplyTemplate()
        {
            EnsureStylingUpToDate();
            var tpl = Template ?? GetDefaultControlTemplate();
            if (_templateApplied && ReferenceEquals(_appliedTemplate, tpl))
                return;
            if (_templateChild != null && tpl != null && ReferenceEquals(_appliedTemplate, tpl))
            {
                _templateApplied = true;
                return;
            }

            if (_templateChild != null)
            {
                ClearTemplatedParentRecursive(_templateChild, this);
                ((ISetLogicalParent)_templateChild).SetParent(null);
                VisualChildren.Remove(_templateChild);
                _templateChild = null;
            }

            _appliedTemplate = tpl;
            _templateApplied = true;

            if (tpl != null)
            {
                var result = tpl.Build(this);
                if (result?.Result != null)
                {
                    var child = result.Result;
                    _templateChild = child;
                    AssignTemplatedParentRecursive(child, this);
                    ((ISetLogicalParent)child).SetParent(this);
                    VisualChildren.Add(child);
                    StyleTemplateSubtreeRecursive(child);
                    var args = new TemplateAppliedEventArgs(result.NameScope);
                    OnApplyTemplate(args);
                    RaiseEvent(args);
                }
            }
        }

        private static void ClearTemplatedParentRecursive(StyledElement element, TemplatedControl owner)
        {
            if (ReferenceEquals(element.TemplatedParent, owner))
                element.TemplatedParent = null;

            if (element is ContentPresenter || element is ItemsPresenter)
                return;

            var lc = ((ILogical)element).LogicalChildren;
            for (int i = 0; i < lc.Count; i++)
            {
                // A child that is a visual child too is visited once, below: twice would double the work at every level.
                if (lc[i] is StyledElement child && !(child is Visual cv && ReferenceEquals(cv.VisualParent, element)))
                    ClearTemplatedParentRecursive(child, owner);
            }
            if (element is Visual v)
            {
                var vc = v.VisualChildren;
                for (int i = 0; i < vc.Count; i++)
                    ClearTemplatedParentRecursive(vc[i], owner);
            }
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

        private static void AssignTemplatedParentRecursive(StyledElement element, TemplatedControl owner)
        {
            if (element.TemplatedParent == null)
                element.TemplatedParent = owner;

            // User content hosted by ContentPresenter/ItemsPresenter belongs to the consumer, not the template!
            if (element is ContentPresenter || element is ItemsPresenter)
                return;

            var lc = ((ILogical)element).LogicalChildren;
            for (int i = 0; i < lc.Count; i++)
            {
                if (lc[i] is StyledElement child)
                    AssignTemplatedParentRecursive(child, owner);
            }
            if (element is Visual v)
            {
                var vc = v.VisualChildren;
                for (int i = 0; i < vc.Count; i++)
                    AssignTemplatedParentRecursive(vc[i], owner);
            }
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

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == TemplateProperty)
            {
                _templateApplied = false;
                OnTemplateChanged(change);
                InvalidateMeasure();
            }
        }

        protected virtual void OnTemplateChanged(AvaloniaPropertyChangedEventArgs e) { }
        protected virtual void OnApplyTemplate(TemplateAppliedEventArgs e) { }
    }
}

namespace Avalonia.Controls.Presenters
{
    public partial class ContentPresenter
    {
        private Control? _presentedChild;
        internal Control? PresentedChild => _presentedChild;

        private bool IsContentPresenterRooted => VisualRoot != null || TemplatedParent != null || Parent != null;

        public sealed override void ApplyTemplate()
        {
            if (IsContentPresenterRooted)
                UpdateChild();
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == ContentProperty || change.Property == ContentTemplateProperty)
            {
                if (IsContentPresenterRooted || (change.Property == ContentProperty && Content == null))
                    UpdateChild();
            }
        }

        public void UpdateChild()
        {
            Control? next = null;
            if (Content != null)
            {
                if (ContentTemplate != null)
                {
                    next = ContentTemplate.Build(Content);
                    if (next != null) next.DataContext = Content;
                }
                else if (Content is Control ctrl)
                {
                    next = ctrl;
                }
                else
                {
                    var tpl = FindDataTemplateForContent(Content);
                    if (tpl != null)
                    {
                        next = tpl.Build(Content);
                        if (next != null) next.DataContext = Content;
                    }
                    else
                    {
                        next = new TextBlock { Text = Content.ToString() ?? string.Empty };
                    }
                }
            }
            if (ReferenceEquals(_presentedChild, next)) return;
            var oldChild = _presentedChild;
            if (_presentedChild != null)
            {
                VisualChildren.Remove(_presentedChild);
                _presentedChild = null;
            }
            if (next != null)
            {
                _presentedChild = next;
                if (!VisualChildren.Contains(next))
                    VisualChildren.Add(next);
            }
            SetDirectStoreValue(ChildProperty, _presentedChild);
            if (!ReferenceEquals(oldChild, _presentedChild))
                RaisePropertyChanged(ChildProperty, oldChild!, _presentedChild!);
        }

        private Templates.IDataTemplate? FindDataTemplateForContent(object data)
        {
            for (StyledElement? cur = this; cur != null; cur = cur.Parent ?? (cur is Visual v ? v.VisualParent as StyledElement : null))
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

        protected override Size MeasureOverride(Size availableSize)
            => LayoutHelper.MeasureChild(_presentedChild, availableSize, Padding, BorderThickness);

        protected override Size ArrangeOverride(Size finalSize)
        {
            if (_presentedChild == null)
                return finalSize;

            var padding = Padding;
            var border = BorderThickness;
            if (UseLayoutRounding)
            {
                double scale = LayoutHelper.GetLayoutScale(this);
                padding = LayoutHelper.RoundLayoutThickness(padding, scale);
                border = LayoutHelper.RoundLayoutThickness(border, scale);
            }

            var total = padding + border;
            var inner = new Rect(finalSize).Deflate(total);
            var desired = _presentedChild.DesiredSize;

            double x = inner.X;
            double w = inner.Width;
            switch (HorizontalContentAlignment)
            {
                case HorizontalAlignment.Left:
                    w = Math.Min(inner.Width, desired.Width);
                    break;
                case HorizontalAlignment.Center:
                    w = Math.Min(inner.Width, desired.Width);
                    x = inner.X + (inner.Width - w) / 2.0;
                    break;
                case HorizontalAlignment.Right:
                    w = Math.Min(inner.Width, desired.Width);
                    x = inner.Right - w;
                    break;
            }

            double y = inner.Y;
            double h = inner.Height;
            switch (VerticalContentAlignment)
            {
                case VerticalAlignment.Top:
                    h = Math.Min(inner.Height, desired.Height);
                    break;
                case VerticalAlignment.Center:
                    h = Math.Min(inner.Height, desired.Height);
                    y = inner.Y + (inner.Height - h) / 2.0;
                    break;
                case VerticalAlignment.Bottom:
                    h = Math.Min(inner.Height, desired.Height);
                    y = inner.Bottom - h;
                    break;
            }

            _presentedChild.Arrange(new Rect(x, y, Math.Max(0, w), Math.Max(0, h)));
            return finalSize;
        }
    }
}

namespace Avalonia.Controls
{
    public partial class StackPanel
    {
        protected override Size MeasureOverride(Size availableSize)
        {
            var orientation = Orientation;
            var spacing = Spacing;
            double totalW = 0, totalH = 0;
            var childConstraint = orientation == Orientation.Horizontal
                ? new Size(double.PositiveInfinity, availableSize.Height)
                : new Size(availableSize.Width, double.PositiveInfinity);

            bool anyVisible = false;
            var children = Children;
            for (int i = 0; i < children.Count; i++)
            {
                var c = children[i];
                c.Measure(childConstraint);
                if (!c.IsVisible) continue;
                var d = c.DesiredSize;
                if (orientation == Orientation.Horizontal)
                {
                    if (anyVisible) totalW += spacing;
                    totalW += d.Width;
                    totalH = Math.Max(totalH, d.Height);
                }
                else
                {
                    if (anyVisible) totalH += spacing;
                    totalH += d.Height;
                    totalW = Math.Max(totalW, d.Width);
                }
                anyVisible = true;
            }
            return new Size(totalW, totalH);
        }

        protected override Size ArrangeOverride(Size finalSize)
        {
            var orientation = Orientation;
            var spacing = Spacing;
            double offset = 0;
            var children = Children;
            for (int i = 0; i < children.Count; i++)
            {
                var c = children[i];
                if (!c.IsVisible) continue;
                var d = c.DesiredSize;
                if (orientation == Orientation.Horizontal)
                {
                    c.Arrange(new Rect(offset, 0, d.Width, Math.Max(finalSize.Height, d.Height)));
                    offset += d.Width + spacing;
                }
                else
                {
                    c.Arrange(new Rect(0, offset, Math.Max(finalSize.Width, d.Width), d.Height));
                    offset += d.Height + spacing;
                }
            }
            return finalSize;
        }
    }

    public partial class Canvas
    {
        protected override Size MeasureOverride(Size availableSize)
        {
            var inf = new Size(double.PositiveInfinity, double.PositiveInfinity);
            var children = Children;
            for (int i = 0; i < children.Count; i++)
                children[i].Measure(inf);
            return default;
        }

        protected override Size ArrangeOverride(Size finalSize)
        {
            var children = Children;
            for (int i = 0; i < children.Count; i++)
            {
                var c = children[i];
                double x = 0, y = 0;
                double left = GetLeft(c);
                double right = GetRight(c);
                double top = GetTop(c);
                double bottom = GetBottom(c);
                if (!double.IsNaN(left)) x = left;
                else if (!double.IsNaN(right)) x = finalSize.Width - c.DesiredSize.Width - right;
                if (!double.IsNaN(top)) y = top;
                else if (!double.IsNaN(bottom)) y = finalSize.Height - c.DesiredSize.Height - bottom;
                c.Arrange(new Rect(new Point(x, y), c.DesiredSize));
            }
            return finalSize;
        }
    }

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
