#nullable enable
using System;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.Linq;
using Avalonia.Animation;
using Avalonia.Controls;
using Avalonia.Controls.Generators;
using Avalonia.Controls.Presenters;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Templates;
using Avalonia.Data;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Utilities;

namespace Avalonia.Controls.Primitives
{
    public partial class RangeBaseValueChangedEventArgs
    {
        public RangeBaseValueChangedEventArgs(double oldValue, double newValue, RoutedEvent? routedEvent)
            : base(routedEvent)
        {
            OldValue = oldValue;
            NewValue = newValue;
        }

        public RangeBaseValueChangedEventArgs(double oldValue, double newValue, RoutedEvent? routedEvent, object? source)
            : base(routedEvent, source)
        {
            OldValue = oldValue;
            NewValue = newValue;
        }

        protected internal RangeBaseValueChangedEventArgs() { }

        public double OldValue { get; init; }
        public double NewValue { get; init; }
    }

    public abstract partial class RangeBase
    {
        private bool _isDataContextChanging;

        public static readonly StyledProperty<double> MinimumProperty =
            AvaloniaProperty.Register<RangeBase, double>(nameof(Minimum), coerce: CoerceMinimum);

        public static readonly StyledProperty<double> MaximumProperty =
            AvaloniaProperty.Register<RangeBase, double>(nameof(Maximum), 100.0, coerce: CoerceMaximum);

        public static readonly StyledProperty<double> ValueProperty =
            AvaloniaProperty.Register<RangeBase, double>(nameof(Value),
                defaultBindingMode: BindingMode.TwoWay,
                coerce: CoerceValue);

        public static readonly StyledProperty<double> SmallChangeProperty =
            AvaloniaProperty.Register<RangeBase, double>(nameof(SmallChange), 1.0);

        public static readonly StyledProperty<double> LargeChangeProperty =
            AvaloniaProperty.Register<RangeBase, double>(nameof(LargeChange), 10.0);

        public static readonly RoutedEvent<RangeBaseValueChangedEventArgs> ValueChangedEvent =
            RoutedEvent.Register<RangeBase, RangeBaseValueChangedEventArgs>(
                nameof(ValueChanged), RoutingStrategies.Bubble);

        protected RangeBase() { }

        public event EventHandler<RangeBaseValueChangedEventArgs>? ValueChanged
        {
            add => AddHandler(ValueChangedEvent, value);
            remove => RemoveHandler(ValueChangedEvent, value);
        }

        public double Minimum
        {
            get => GetValue(MinimumProperty);
            set => SetValue(MinimumProperty, value);
        }

        public double Maximum
        {
            get => GetValue(MaximumProperty);
            set => SetValue(MaximumProperty, value);
        }

        public double Value
        {
            get => GetValue(ValueProperty);
            set => SetValue(ValueProperty, value);
        }

        public double SmallChange
        {
            get => GetValue(SmallChangeProperty);
            set => SetValue(SmallChangeProperty, value);
        }

        public double LargeChange
        {
            get => GetValue(LargeChangeProperty);
            set => SetValue(LargeChangeProperty, value);
        }

        private static bool ValidateDouble(double value) => !double.IsInfinity(value) && !double.IsNaN(value);

        private static double CoerceMinimum(AvaloniaObject sender, double value)
            => ValidateDouble(value) ? value : sender.GetValue(MinimumProperty);

        private static double CoerceMaximum(AvaloniaObject sender, double value)
        {
            if (!ValidateDouble(value))
                return sender.GetValue(MaximumProperty);
            if (sender is RangeBase rb && !rb.IsInitialized)
                return value;
            return Math.Max(value, sender.GetValue(MinimumProperty));
        }

        private static double CoerceValue(AvaloniaObject sender, double value)
        {
            if (!ValidateDouble(value))
                return sender.GetValue(ValueProperty);
            if (sender is RangeBase rb && !rb.IsInitialized)
                return value;
            return Math.Clamp(value, sender.GetValue(MinimumProperty), sender.GetValue(MaximumProperty));
        }

        protected override void OnInitialized()
        {
            base.OnInitialized();
            CoerceValue(MaximumProperty);
            CoerceValue(ValueProperty);
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == MinimumProperty)
            {
                if (IsInitialized && !_isDataContextChanging)
                {
                    CoerceValue(MaximumProperty);
                    CoerceValue(ValueProperty);
                }
            }
            else if (change.Property == MaximumProperty)
            {
                if (IsInitialized && !_isDataContextChanging)
                {
                    CoerceValue(MinimumProperty);
                    CoerceValue(ValueProperty);
                }
            }
            else if (change.Property == ValueProperty)
            {
                RaiseEvent(new RangeBaseValueChangedEventArgs(
                    change.GetOldValue<double>(),
                    change.GetNewValue<double>(),
                    ValueChangedEvent,
                    this));
            }
        }

        protected override void OnDataContextBeginUpdate()
        {
            _isDataContextChanging = true;
            base.OnDataContextBeginUpdate();
        }

        protected override void OnDataContextEndUpdate()
        {
            base.OnDataContextEndUpdate();
            _isDataContextChanging = false;
        }
    }
}

namespace Avalonia.Controls.Mixins
{
    public static partial class PressedMixin
    {
        public static void Attach<TControl>() where TControl : Control
        {
            InputElement.PointerPressedEvent.AddClassHandler<TControl>(static (x, e) =>
            {
                if (e.GetCurrentPoint(x).Properties.IsLeftButtonPressed)
                    x.Classes.Set(":pressed", true);
            }, RoutingStrategies.Tunnel | RoutingStrategies.Bubble, handledEventsToo: true);

            InputElement.PointerReleasedEvent.AddClassHandler<TControl>(static (x, _) =>
            {
                x.Classes.Set(":pressed", false);
            }, RoutingStrategies.Tunnel | RoutingStrategies.Bubble, handledEventsToo: true);

            InputElement.PointerCaptureLostEvent.AddClassHandler<TControl>(static (x, _) =>
            {
                x.Classes.Set(":pressed", false);
            }, RoutingStrategies.Tunnel | RoutingStrategies.Bubble, handledEventsToo: true);
        }
    }

    public static partial class SelectableMixin
    {
        public static void Attach<TControl>(AvaloniaProperty<bool> isSelected) where TControl : Control
        {
            isSelected.Changed.AddClassHandler<TControl>(static (x, e) =>
            {
                if (e.NewValue is bool b)
                    x.Classes.Set(":selected", b);
                x.RaiseEvent(new global::Avalonia.Interactivity.RoutedEventArgs(SelectingItemsControl.IsSelectedChangedEvent, x));
            });
        }
    }
}

namespace Avalonia.Controls.Generators
{
    public partial class ItemContainerGenerator
    {
        private readonly ItemsControl? _owner;

        internal ItemContainerGenerator(ItemsControl owner) => _owner = owner;
        protected internal ItemContainerGenerator() { }

        public bool NeedsContainer(object? item, int index, out object? recycleKey)
        {
            if (_owner != null)
                return _owner.NeedsContainerOverride(item, index, out recycleKey);
            recycleKey = null;
            return item is not Control;
        }

        public Control CreateContainer(object? item, int index, object? recycleKey)
        {
            if (_owner != null)
                return _owner.CreateContainerForItemOverride(item, index, recycleKey);
            return new ContentPresenter { Content = item };
        }

        public void PrepareItemContainer(Control container, object? item, int index)
        {
            if (_owner == null) return;
            if (container is ContentControl cc && !ReferenceEquals(cc, item))
            {
                cc.Content = item;
                if (_owner.ItemTemplate != null && cc.ContentTemplate == null)
                    cc.ContentTemplate = _owner.ItemTemplate;
                if (_owner.ItemContainerTheme != null && cc.Theme == null)
                    cc.Theme = _owner.ItemContainerTheme;
            }
            else if (container is ContentPresenter cp && !ReferenceEquals(cp, item))
            {
                cp.Content = item;
                if (_owner.ItemTemplate != null && cp.ContentTemplate == null)
                    cp.ContentTemplate = _owner.ItemTemplate;
            }
            _owner.PrepareContainerForItemOverride(container, item, index);
        }

        public void ItemContainerPrepared(Control container, object? item, int index)
        {
            _owner?.ContainerForItemPreparedOverride(container, item, index);
        }

        public void ItemContainerIndexChanged(Control container, int oldIndex, int newIndex)
        {
            _owner?.NotifyContainerIndexChanged(container, oldIndex, newIndex);
        }

        public void ClearItemContainer(Control container)
        {
            _owner?.ClearContainerForItemOverride(container);
        }
    }
}

namespace Avalonia.Controls
{
    public abstract partial class VirtualizingPanel
    {
        private ItemsControl? _itemsControl;
        private IReadOnlyList<object?> _items = Array.Empty<object?>();
        private ItemContainerGenerator? _generator;

        protected VirtualizingPanel() { }

        internal virtual bool UsesCustomVirtualization => false;

        public ItemContainerGenerator? ItemContainerGenerator => _generator;
        protected IReadOnlyList<object?> Items => _items;
        protected ItemsControl? ItemsControl => _itemsControl;

        internal void Attach(ItemsControl itemsControl)
        {
            var old = _itemsControl;
            _itemsControl = itemsControl;
            _generator = itemsControl.ItemContainerGenerator;
            _items = itemsControl.ItemsView;
            OnItemsControlChanged(old);
        }

        internal void Detach()
        {
            var old = _itemsControl;
            _itemsControl = null;
            _generator = null;
            _items = Array.Empty<object?>();
            OnItemsControlChanged(old);
        }

        internal void RefreshItems(IReadOnlyList<object?> items, NotifyCollectionChangedEventArgs e)
        {
            _items = items;
            OnItemsChanged(items, e);
        }

        protected void AddInternalChild(Control control)
        {
            if (control != null && !Children.Contains(control))
                Children.Add(control);
        }

        protected void InsertInternalChild(int index, Control control)
        {
            if (control != null)
                Children.Insert(Math.Clamp(index, 0, Children.Count), control);
        }

        protected void RemoveInternalChild(Control child)
        {
            if (child != null)
                Children.Remove(child);
        }

        protected void RemoveInternalChildRange(int index, int count)
        {
            for (int i = 0; i < count && index < Children.Count; i++)
                Children.RemoveAt(index);
        }

        protected internal abstract Control? ContainerFromIndex(int index);
        protected abstract IInputElement? GetControl(NavigationDirection direction, IInputElement? from, bool wrap);
        protected internal abstract IEnumerable<Control>? GetRealizedContainers();
        protected internal abstract int IndexFromContainer(Control container);
        protected virtual void OnItemsChanged(IReadOnlyList<object?> items, NotifyCollectionChangedEventArgs e) { }
        protected virtual void OnItemsControlChanged(ItemsControl? oldValue) { }
        protected internal abstract Control? ScrollIntoView(int index);

        IInputElement? INavigableContainer.GetControl(NavigationDirection direction, IInputElement? from, bool wrap)
            => GetControl(direction, from, wrap);
    }

    public partial class Carousel
    {
        public static readonly StyledProperty<IPageTransition?> PageTransitionProperty =
            AvaloniaProperty.Register<Carousel, IPageTransition?>(nameof(PageTransition));

        public static readonly StyledProperty<bool> IsSwipeEnabledProperty =
            AvaloniaProperty.Register<Carousel, bool>(nameof(IsSwipeEnabled), defaultValue: false);

        public static readonly StyledProperty<double> ViewportFractionProperty =
            AvaloniaProperty.Register<Carousel, double>(
                nameof(ViewportFraction),
                defaultValue: 1.0,
                coerce: static (_, value) => double.IsFinite(value) && value > 0 ? value : 1.0);

        public static readonly DirectProperty<Carousel, bool> IsSwipingProperty =
            AvaloniaProperty.RegisterDirect<Carousel, bool>(nameof(IsSwiping), static o => o.IsSwiping);

        private static readonly FuncTemplate<Panel?> DefaultPanel =
            new(() => new VirtualizingCarouselPanel());

        private static readonly IControlTemplate s_defaultCarouselTemplate =
            new FuncControlTemplate<Carousel>((parent, scope) =>
            {
                var presenter = new ItemsPresenter
                {
                    Name = "PART_ItemsPresenter",
                    TemplatedParent = parent,
                };
                scope.Register("PART_ItemsPresenter", presenter);
                var sv = new ScrollViewer
                {
                    Name = "PART_ScrollViewer",
                    HorizontalScrollBarVisibility = ScrollBarVisibility.Hidden,
                    VerticalScrollBarVisibility = ScrollBarVisibility.Hidden,
                    Content = presenter,
                };
                scope.Register("PART_ScrollViewer", sv);
                return sv;
            });

        private IScrollable? _scroller;
        private bool _isSwiping;

        static Carousel()
        {
            SelectionModeProperty.OverrideDefaultValue<Carousel>(SelectionMode.AlwaysSelected);
            ItemsPanelProperty.OverrideDefaultValue<Carousel>(DefaultPanel);
        }

        public Carousel() { }

        internal override IControlTemplate? GetDefaultControlTemplate() => s_defaultCarouselTemplate;

        public IPageTransition? PageTransition
        {
            get => GetValue(PageTransitionProperty);
            set => SetValue(PageTransitionProperty, value);
        }

        public bool IsSwipeEnabled
        {
            get => GetValue(IsSwipeEnabledProperty);
            set => SetValue(IsSwipeEnabledProperty, value);
        }

        public double ViewportFraction
        {
            get => GetValue(ViewportFractionProperty);
            set => SetValue(ViewportFractionProperty, value);
        }

        public bool IsSwiping
        {
            get => _isSwiping;
            internal set => SetAndRaise(IsSwipingProperty, ref _isSwiping, value);
        }

        public void Next()
        {
            if (ItemCount == 0) return;
            if (SelectedIndex < ItemCount - 1)
                ++SelectedIndex;
            else if (WrapSelection)
                SelectedIndex = 0;
        }

        public void Previous()
        {
            if (ItemCount == 0) return;
            if (SelectedIndex > 0)
                --SelectedIndex;
            else if (WrapSelection)
                SelectedIndex = ItemCount - 1;
        }

        internal PageSlide.SlideAxis? GetTransitionAxis()
        {
            var transition = PageTransition;
            if (transition is CompositePageTransition composite && composite.PageTransitions != null)
            {
                foreach (var t in composite.PageTransitions)
                {
                    if (t is PageSlide slide) return slide.Orientation;
                }
                return null;
            }
            return transition is PageSlide ps ? ps.Orientation : null;
        }

        internal PageSlide.SlideAxis GetLayoutAxis() => GetTransitionAxis() ?? PageSlide.SlideAxis.Horizontal;

        protected override void OnKeyDown(KeyEventArgs e)
        {
            if (e.Handled) return;
            if (e.Key is Key.Left or Key.Right or Key.Up or Key.Down or Key.Home or Key.End)
            {
                if (ItemCount == 0) return;

                var axis = Math.Abs(ViewportFraction - 1d) > 1e-6 ? GetLayoutAxis() : GetTransitionAxis();
                bool isVertical = axis == PageSlide.SlideAxis.Vertical;
                bool isHorizontal = axis == PageSlide.SlideAxis.Horizontal;

                switch (e.Key)
                {
                    case Key.Left when !isVertical:
                    case Key.Up when !isHorizontal:
                        Previous();
                        e.Handled = true;
                        break;
                    case Key.Right when !isVertical:
                    case Key.Down when !isHorizontal:
                        Next();
                        e.Handled = true;
                        break;
                    case Key.Home:
                        SelectedIndex = 0;
                        e.Handled = true;
                        break;
                    case Key.End:
                        SelectedIndex = ItemCount - 1;
                        e.Handled = true;
                        break;
                }
                return;
            }
            base.OnKeyDown(e);
        }

        protected override Size ArrangeOverride(Size finalSize)
        {
            var result = base.ArrangeOverride(finalSize);
            SyncScrollOffset();
            return result;
        }

        protected override void OnApplyTemplate(TemplateAppliedEventArgs e)
        {
            base.OnApplyTemplate(e);
            _scroller = e.NameScope.Find<IScrollable>("PART_ScrollViewer");
            SyncScrollOffset();
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == SelectedIndexProperty)
            {
                SyncScrollOffset();
                if (ItemsPanelRoot is VirtualizingCarouselPanel panel)
                    panel.InvalidateMeasure();
            }
            else if (change.Property == IsSwipeEnabledProperty ||
                     change.Property == PageTransitionProperty ||
                     change.Property == ViewportFractionProperty ||
                     change.Property == WrapSelectionProperty)
            {
                if (ItemsPanelRoot is VirtualizingCarouselPanel panel)
                {
                    panel.RefreshGestureRecognizer();
                    panel.SyncSelectionOffset(SelectedIndex);
                    panel.InvalidateMeasure();
                }
                SyncScrollOffset();
            }
        }

        private Vector CreateScrollOffset(int selectedIndex)
        {
            double primary = Math.Max(0, selectedIndex);
            return GetLayoutAxis() == PageSlide.SlideAxis.Vertical
                ? new Vector(0, primary)
                : new Vector(primary, 0);
        }

        private void SyncScrollOffset()
        {
            if (ItemsPanelRoot is VirtualizingCarouselPanel panel)
            {
                panel.SyncSelectionOffset(SelectedIndex);
                if (Math.Abs(ViewportFraction - 1.0) > 1e-6)
                    return;
            }
            if (_scroller != null)
                _scroller.Offset = CreateScrollOffset(SelectedIndex);
        }
    }

    public partial class VirtualizingCarouselPanel
    {
        private sealed class ViewportRealizedItem
        {
            public ViewportRealizedItem(int itemIndex, Control control)
            {
                ItemIndex = itemIndex;
                Control = control;
            }
            public int ItemIndex { get; }
            public Control Control { get; }
        }

        private static readonly AttachedProperty<object?> RecycleKeyProperty =
            AvaloniaProperty.RegisterAttached<VirtualizingCarouselPanel, Control, object?>("RecycleKey");

        private static readonly object s_itemIsItsOwnContainer = new();
        private Size _extent;
        private Vector _offset;
        private Size _viewport;
        private Dictionary<object, Stack<Control>>? _recyclePool;
        private readonly Dictionary<int, ViewportRealizedItem> _viewportRealized = new();
        private Control? _realized;
        private int _realizedIndex = -1;
        private EventHandler? _scrollInvalidated;
        private bool _canHorizontallyScroll;
        private bool _canVerticallyScroll;
        private Input.GestureRecognizers.SwipeGestureRecognizer? _swipeGestureRecognizer;

        public VirtualizingCarouselPanel() { }

        internal void RefreshGestureRecognizer()
        {
            if (ItemsControl is not Carousel carousel || !carousel.IsSwipeEnabled)
            {
                if (_swipeGestureRecognizer != null)
                    _swipeGestureRecognizer.IsEnabled = false;
                return;
            }

            var axis = UsesViewportFractionLayout() ? carousel.GetLayoutAxis() : carousel.GetTransitionAxis();
            bool canH = axis != PageSlide.SlideAxis.Vertical;
            bool canV = axis != PageSlide.SlideAxis.Horizontal;

            if (_swipeGestureRecognizer == null)
            {
                _swipeGestureRecognizer = new Input.GestureRecognizers.SwipeGestureRecognizer
                {
                    CanHorizontallySwipe = canH,
                    CanVerticallySwipe = canV,
                    IsEnabled = true,
                };
                GestureRecognizers.Add(_swipeGestureRecognizer);
            }
            else
            {
                _swipeGestureRecognizer.CanHorizontallySwipe = canH;
                _swipeGestureRecognizer.CanVerticallySwipe = canV;
                _swipeGestureRecognizer.IsEnabled = true;
            }
        }

        protected override void OnItemsControlChanged(ItemsControl? oldValue)
        {
            base.OnItemsControlChanged(oldValue);
            RefreshGestureRecognizer();
            InvalidateMeasure();
        }

        protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnAttachedToVisualTree(e);
            RefreshGestureRecognizer();
        }

        protected override void OnDetachedFromVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnDetachedFromVisualTree(e);
            if (_swipeGestureRecognizer != null)
                _swipeGestureRecognizer.IsEnabled = false;
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
        }

        internal override bool UsesCustomVirtualization => true;

        bool ILogicalScrollable.CanHorizontallyScroll { get => _canHorizontallyScroll; set => _canHorizontallyScroll = value; }
        bool ILogicalScrollable.CanVerticallyScroll { get => _canVerticallyScroll; set => _canVerticallyScroll = value; }
        bool IScrollable.CanHorizontallyScroll => _canHorizontallyScroll;
        bool IScrollable.CanVerticallyScroll => _canVerticallyScroll;
        bool ILogicalScrollable.IsLogicalScrollEnabled => true;
        Size ILogicalScrollable.ScrollSize => new(1, 1);
        Size ILogicalScrollable.PageScrollSize => new(1, 1);
        Size IScrollable.Extent => Extent;
        Size IScrollable.Viewport => Viewport;

        Vector IScrollable.Offset
        {
            get => _offset;
            set => SetOffset(value);
        }

        event EventHandler? ILogicalScrollable.ScrollInvalidated
        {
            add => _scrollInvalidated += value;
            remove => _scrollInvalidated -= value;
        }

        bool ILogicalScrollable.BringIntoView(Control target, Rect targetRect) => false;
        Control? ILogicalScrollable.GetControlInDirection(NavigationDirection direction, Control? from) => null;
        void ILogicalScrollable.RaiseScrollInvalidated(EventArgs e) => _scrollInvalidated?.Invoke(this, e);

        private Size Extent
        {
            get => _extent;
            set
            {
                if (_extent != value)
                {
                    _extent = value;
                    _scrollInvalidated?.Invoke(this, EventArgs.Empty);
                }
            }
        }

        private Size Viewport
        {
            get => _viewport;
            set
            {
                if (_viewport != value)
                {
                    _viewport = value;
                    _scrollInvalidated?.Invoke(this, EventArgs.Empty);
                }
            }
        }

        private static bool AreClose(double a, double b)
            => a == b || Math.Abs(a - b) < 1e-6;

        private bool UsesViewportFractionLayout()
            => ItemsControl is Carousel c && !AreClose(c.ViewportFraction, 1.0);

        private PageSlide.SlideAxis GetLayoutAxis()
            => (ItemsControl as Carousel)?.GetLayoutAxis() ?? PageSlide.SlideAxis.Horizontal;

        private double GetViewportFraction() => (ItemsControl as Carousel)?.ViewportFraction ?? 1.0;
        private double GetViewportUnits() => 1.0 / GetViewportFraction();
        private double GetPrimaryOffset(Vector offset) => GetLayoutAxis() == PageSlide.SlideAxis.Vertical ? offset.Y : offset.X;
        private double GetPrimarySize(Size size) => GetLayoutAxis() == PageSlide.SlideAxis.Vertical ? size.Height : size.Width;
        private double GetCrossSize(Size size) => GetLayoutAxis() == PageSlide.SlideAxis.Vertical ? size.Width : size.Height;
        private Size CreateLogicalSize(double primary) => GetLayoutAxis() == PageSlide.SlideAxis.Vertical ? new Size(1, primary) : new Size(primary, 1);
        private Size CreateItemSize(double primary, double cross) => GetLayoutAxis() == PageSlide.SlideAxis.Vertical ? new Size(cross, primary) : new Size(primary, cross);
        private Rect CreateItemRect(double primaryOffset, double primarySize, double crossSize)
            => GetLayoutAxis() == PageSlide.SlideAxis.Vertical
                ? new Rect(0, primaryOffset, crossSize, primarySize)
                : new Rect(primaryOffset, 0, primarySize, crossSize);
        private Vector WithPrimaryOffset(Vector offset, double primary)
            => GetLayoutAxis() == PageSlide.SlideAxis.Vertical ? new Vector(offset.X, primary) : new Vector(primary, offset.Y);

        private bool UsesViewportWrapLayout()
            => UsesViewportFractionLayout() && ItemsControl is Carousel { WrapSelection: true } && Items.Count > 1;

        private static int NormalizeIndex(int index, int count) => ((index % count) + count) % count;

        private double GetNearestLogicalOffset(int itemIndex, double referenceOffset)
        {
            if (!UsesViewportWrapLayout() || Items.Count == 0)
                return Math.Clamp(itemIndex, 0, Math.Max(0, Items.Count - 1));
            int wrapSpan = Items.Count;
            double mult = Math.Round((referenceOffset - itemIndex) / wrapSpan);
            return itemIndex + mult * wrapSpan;
        }

        private IReadOnlyList<(int LogicalIndex, int ItemIndex)> GetRequiredViewportSlots(double primaryOffset)
        {
            if (Items.Count == 0)
                return Array.Empty<(int, int)>();
            double viewportUnits = GetViewportUnits();
            double edgeInset = (viewportUnits - 1.0) / 2.0;
            int start = (int)Math.Floor(primaryOffset - edgeInset);
            int end = (int)Math.Ceiling(primaryOffset + viewportUnits - edgeInset) - 1;

            if (!UsesViewportWrapLayout())
            {
                start = Math.Max(0, start);
                end = Math.Min(Items.Count - 1, end);
                if (start > end) return Array.Empty<(int, int)>();
                var res = new (int, int)[end - start + 1];
                for (int i = 0; i < res.Length; i++) res[i] = (start + i, start + i);
                return res;
            }

            var best = new Dictionary<int, int>();
            for (int logical = start; logical <= end; logical++)
            {
                int itemIdx = NormalizeIndex(logical, Items.Count);
                if (!best.TryGetValue(itemIdx, out int existing) ||
                    Math.Abs(logical - primaryOffset) < Math.Abs(existing - primaryOffset))
                {
                    best[itemIdx] = logical;
                }
            }
            return best.Select(kv => (kv.Value, kv.Key)).OrderBy(x => x.Value).ToArray();
        }

        private void SetOffset(Vector value)
        {
            if (UsesViewportFractionLayout())
            {
                double oldP = GetPrimaryOffset(_offset);
                double newP = GetPrimaryOffset(value);
                if (AreClose(oldP, newP)) { _offset = value; return; }
                _offset = value;
                InvalidateMeasure();
                _scrollInvalidated?.Invoke(this, EventArgs.Empty);
                return;
            }
            if ((int)_offset.X != (int)value.X || (int)_offset.Y != (int)value.Y)
                InvalidateMeasure();
            _offset = value;
        }

        internal void SyncSelectionOffset(int selectedIndex)
        {
            if (selectedIndex < 0) return;
            if (!UsesViewportFractionLayout())
            {
                SetOffset(WithPrimaryOffset(_offset, selectedIndex));
                return;
            }
            double target = GetNearestLogicalOffset(selectedIndex, GetPrimaryOffset(_offset));
            SetOffset(WithPrimaryOffset(_offset, target));
        }

        private void ClearViewportRealized()
        {
            if (_viewportRealized.Count == 0) return;
            foreach (var item in _viewportRealized.Values.ToArray())
                RecycleElement(item.Control);
            _viewportRealized.Clear();
        }

        private void ResetSinglePageState()
        {
            if (_realized != null)
            {
                RecycleElement(_realized);
                _realized = null;
                _realizedIndex = -1;
            }
        }

        private Size ResolveLayoutSize(Size availableSize)
        {
            var owner = ItemsControl as Control;
            double Resolve(double avail, double bounds, double ownerBounds, double ownerExplicit)
            {
                if (!double.IsInfinity(avail) && avail > 0) return avail;
                if (bounds > 0) return bounds;
                if (ownerBounds > 0) return ownerBounds;
                return double.IsNaN(ownerExplicit) ? 0 : ownerExplicit;
            }
            return new Size(
                Resolve(availableSize.Width, Bounds.Width, owner?.Bounds.Width ?? 0, owner?.Width ?? double.NaN),
                Resolve(availableSize.Height, Bounds.Height, owner?.Bounds.Height ?? 0, owner?.Height ?? double.NaN));
        }

        protected override Size MeasureOverride(Size availableSize)
        {
            if (UsesViewportFractionLayout())
                return MeasureViewportFractionOverride(availableSize);
            ClearViewportRealized();
            return MeasureSinglePageOverride(availableSize);
        }

        private Size MeasureSinglePageOverride(Size availableSize)
        {
            var items = Items;
            int index = (ItemsControl as Carousel)?.SelectedIndex ?? (int)GetPrimaryOffset(_offset);

            if (index != _realizedIndex)
            {
                if (_realized != null)
                {
                    RecycleElement(_realized);
                    _realized = null;
                    _realizedIndex = -1;
                }
                if (index >= 0 && index < items.Count)
                {
                    _realized = GetOrCreateElement(items, index);
                    _realizedIndex = index;
                }
            }

            if (_realized == null)
            {
                Extent = Viewport = new Size(0, 0);
                return default;
            }

            _realized.IsVisible = true;
            _realized.Measure(availableSize);
            Extent = new Size(items.Count, 1);
            Viewport = new Size(1, 1);
            return _realized.DesiredSize;
        }

        private Size MeasureViewportFractionOverride(Size availableSize)
        {
            ResetSinglePageState();
            if (Items.Count == 0)
            {
                ClearViewportRealized();
                Extent = Viewport = new Size(0, 0);
                return default;
            }
            var layoutSize = ResolveLayoutSize(availableSize);
            double primarySize = GetPrimarySize(layoutSize);
            double crossSize = GetCrossSize(layoutSize);
            double viewportUnits = GetViewportUnits();
            if (primarySize <= 0 || viewportUnits <= 0)
            {
                ClearViewportRealized();
                Extent = Viewport = new Size(0, 0);
                return default;
            }

            double itemPrimarySize = primarySize / viewportUnits;
            var itemSize = CreateItemSize(itemPrimarySize, crossSize);
            var requiredSlots = GetRequiredViewportSlots(GetPrimaryOffset(_offset));
            var requiredMap = requiredSlots.ToDictionary(x => x.LogicalIndex, x => x.ItemIndex);

            foreach (var entry in _viewportRealized.ToArray())
            {
                if (!requiredMap.TryGetValue(entry.Key, out int itemIdx) || entry.Value.ItemIndex != itemIdx)
                {
                    RecycleElement(entry.Value.Control);
                    _viewportRealized.Remove(entry.Key);
                }
            }

            foreach (var slot in requiredSlots)
            {
                if (!_viewportRealized.ContainsKey(slot.LogicalIndex))
                    _viewportRealized[slot.LogicalIndex] = new ViewportRealizedItem(slot.ItemIndex, GetOrCreateElement(Items, slot.ItemIndex));
            }

            double maxCross = 0;
            foreach (var entry in _viewportRealized.Values)
            {
                entry.Control.IsVisible = true;
                entry.Control.Measure(itemSize);
                maxCross = Math.Max(maxCross, GetCrossSize(entry.Control.DesiredSize));
            }

            Viewport = CreateLogicalSize(viewportUnits);
            Extent = CreateLogicalSize(Math.Max(0, Items.Count + viewportUnits - 1));
            double desiredPrimary = double.IsInfinity(primarySize) ? itemPrimarySize * viewportUnits : primarySize;
            double desiredCross = double.IsInfinity(crossSize) ? maxCross : crossSize;
            return CreateItemSize(desiredPrimary, desiredCross);
        }

        protected override Size ArrangeOverride(Size finalSize)
        {
            if (UsesViewportFractionLayout())
            {
                double primarySize = GetPrimarySize(finalSize);
                double crossSize = GetCrossSize(finalSize);
                double viewportUnits = GetViewportUnits();
                if (primarySize <= 0 || viewportUnits <= 0) return finalSize;
                if (_viewportRealized.Count == 0 && Items.Count > 0) { InvalidateMeasure(); return finalSize; }
                double itemPrimarySize = primarySize / viewportUnits;
                double edgeInset = (viewportUnits - 1.0) / 2.0;
                double primaryOffset = GetPrimaryOffset(_offset);
                foreach (var entry in _viewportRealized.OrderBy(x => x.Key))
                {
                    double itemOffset = (edgeInset + entry.Key - primaryOffset) * itemPrimarySize;
                    entry.Value.Control.IsVisible = true;
                    entry.Value.Control.Arrange(CreateItemRect(itemOffset, itemPrimarySize, crossSize));
                }
                return finalSize;
            }

            if (_realized != null)
            {
                _realized.IsVisible = true;
                _realized.Arrange(new Rect(finalSize));
            }
            return finalSize;
        }

        protected override IInputElement? GetControl(NavigationDirection direction, IInputElement? from, bool wrap) => null;

        protected internal override Control? ContainerFromIndex(int index)
        {
            if (index < 0 || index >= Items.Count) return null;
            var vr = _viewportRealized.Values.FirstOrDefault(x => x.ItemIndex == index);
            if (vr != null) return vr.Control;
            if (index == _realizedIndex) return _realized;
            if (Items[index] is Control c && ReferenceEquals(c.GetValue(RecycleKeyProperty), s_itemIsItsOwnContainer))
                return c;
            return null;
        }

        protected internal override IEnumerable<Control>? GetRealizedContainers()
        {
            if (_viewportRealized.Count > 0)
                return _viewportRealized.OrderBy(x => x.Key).Select(x => x.Value.Control).ToArray();
            return _realized != null ? new[] { _realized } : Array.Empty<Control>();
        }

        protected internal override int IndexFromContainer(Control container)
        {
            foreach (var entry in _viewportRealized)
                if (ReferenceEquals(entry.Value.Control, container))
                    return entry.Value.ItemIndex;
            return ReferenceEquals(container, _realized) ? _realizedIndex : -1;
        }

        protected internal override Control? ScrollIntoView(int index) => null;

        protected override void OnItemsChanged(IReadOnlyList<object?> items, NotifyCollectionChangedEventArgs e)
        {
            base.OnItemsChanged(items, e);
            if (UsesViewportFractionLayout() || _viewportRealized.Count > 0)
            {
                ClearViewportRealized();
                InvalidateMeasure();
                return;
            }

            void Add(int index, int count)
            {
                if (_realized == null) { InvalidateMeasure(); return; }
                if (index <= _realizedIndex) _realizedIndex += count;
            }

            void Remove(int index, int count)
            {
                int end = index + count - 1;
                if (_realized != null && index <= _realizedIndex && end >= _realizedIndex)
                {
                    RecycleElement(_realized);
                    _realized = null;
                    _realizedIndex = -1;
                }
                else if (index < _realizedIndex)
                {
                    _realizedIndex -= count;
                }
            }

            switch (e.Action)
            {
                case NotifyCollectionChangedAction.Add:
                    Add(e.NewStartingIndex, e.NewItems?.Count ?? 0);
                    break;
                case NotifyCollectionChangedAction.Remove:
                    Remove(e.OldStartingIndex, e.OldItems?.Count ?? 0);
                    break;
                case NotifyCollectionChangedAction.Replace:
                    if (e.OldStartingIndex < 0) goto case NotifyCollectionChangedAction.Reset;
                    Remove(e.OldStartingIndex, e.OldItems?.Count ?? 0);
                    Add(e.NewStartingIndex, e.NewItems?.Count ?? 0);
                    break;
                case NotifyCollectionChangedAction.Move:
                    if (e.OldStartingIndex < 0) goto case NotifyCollectionChangedAction.Reset;
                    int cnt = e.OldItems?.Count ?? 1;
                    Remove(e.OldStartingIndex, cnt);
                    int insertIdx = e.NewStartingIndex;
                    if (e.NewStartingIndex > e.OldStartingIndex) insertIdx -= cnt - 1;
                    Add(insertIdx, cnt);
                    break;
                case NotifyCollectionChangedAction.Reset:
                    ResetSinglePageState();
                    break;
            }
            InvalidateMeasure();
        }

        private Control GetOrCreateElement(IReadOnlyList<object?> items, int index)
        {
            var existing = _viewportRealized.Values.FirstOrDefault(x => x.ItemIndex == index)?.Control
                ?? (_realizedIndex == index ? _realized : null);
            if (existing != null) return existing;

            var item = items[index];
            var generator = ItemContainerGenerator!;
            if (generator.NeedsContainer(item, index, out var recycleKey))
            {
                if (recycleKey != null && _recyclePool?.TryGetValue(recycleKey, out var pool) == true && pool.Count > 0)
                {
                    var recycled = pool.Pop();
                    recycled.IsVisible = true;
                    generator.PrepareItemContainer(recycled, item, index);
                    generator.ItemContainerPrepared(recycled, item, index);
                    return recycled;
                }
                var container = generator.CreateContainer(item, index, recycleKey);
                container.SetValue(RecycleKeyProperty, recycleKey);
                generator.PrepareItemContainer(container, item, index);
                AddInternalChild(container);
                generator.ItemContainerPrepared(container, item, index);
                return container;
            }
            else
            {
                var ctrl = (Control)item!;
                if (!ctrl.IsSet(RecycleKeyProperty))
                {
                    generator.PrepareItemContainer(ctrl, ctrl, index);
                    AddInternalChild(ctrl);
                    ctrl.SetValue(RecycleKeyProperty, s_itemIsItsOwnContainer);
                    generator.ItemContainerPrepared(ctrl, item, index);
                }
                ctrl.IsVisible = true;
                return ctrl;
            }
        }

        private void RecycleElement(Control element)
        {
            var recycleKey = element.GetValue(RecycleKeyProperty);
            element.IsVisible = false;
            if (ReferenceEquals(recycleKey, s_itemIsItsOwnContainer))
                return;
            ItemContainerGenerator?.ClearItemContainer(element);
            if (recycleKey == null) return;
            _recyclePool ??= new();
            if (!_recyclePool.TryGetValue(recycleKey, out var pool))
            {
                pool = new();
                _recyclePool[recycleKey] = pool;
            }
            pool.Push(element);
        }
    }
}
