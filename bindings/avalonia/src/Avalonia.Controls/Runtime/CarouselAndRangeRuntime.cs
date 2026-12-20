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

        private bool _isSwiping;

        public Carousel() { }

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
    }

    /// <summary>FerroUI makes, places and moves the items of a carousel.</summary>
    public partial class VirtualizingCarouselPanel
    {
        public VirtualizingCarouselPanel() { }

        protected override IInputElement? GetControl(NavigationDirection direction, IInputElement? from, bool wrap) => null;
        protected internal override Control? ContainerFromIndex(int index) => ItemsControl?.ContainerFromIndex(index);
        protected internal override IEnumerable<Control>? GetRealizedContainers() => ItemsControl?.GetRealizedContainers();
        protected internal override int IndexFromContainer(Control container) => ItemsControl?.IndexFromContainer(container) ?? -1;
        protected internal override Control? ScrollIntoView(int index) => null;
    }
}
