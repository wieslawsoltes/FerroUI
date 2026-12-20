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
    [global::FerroUI.Avalonia.Interop.FerroHears("Value")]
    public abstract partial class RangeBase
    {
        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == ValueProperty) RaiseEvent(new RangeBaseValueChangedEventArgs(change.GetOldValue<double>(), change.GetNewValue<double>(), ValueChangedEvent, this));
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

        internal virtual bool UsesCustomVirtualization => false;

        public ItemContainerGenerator? ItemContainerGenerator => _generator;
        protected IReadOnlyList<object?> Items => _items;
        protected ItemsControl? ItemsControl => _itemsControl;

        internal void Attach(ItemsControl itemsControl)
        {
            var old = _itemsControl;
            if (ReferenceEquals(old, itemsControl)) return;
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

        IInputElement? INavigableContainer.GetControl(NavigationDirection direction, IInputElement? from, bool wrap)
            => GetControl(direction, from, wrap);
    }

    /// <summary>FerroUI makes, places and moves the items of a carousel.</summary>
    public partial class VirtualizingCarouselPanel
    {
        protected override IInputElement? GetControl(NavigationDirection direction, IInputElement? from, bool wrap) => null;
        protected internal override Control? ContainerFromIndex(int index) => ItemsControl?.ContainerFromIndex(index);
        protected internal override IEnumerable<Control>? GetRealizedContainers() => ItemsControl?.GetRealizedContainers();
        protected internal override int IndexFromContainer(Control container) => ItemsControl?.IndexFromContainer(container) ?? -1;
        protected internal override Control? ScrollIntoView(int index) => null;
    }

    /// <summary>FerroUI makes the items that are in view.</summary>
    public partial class VirtualizingStackPanel
    {
        protected override IInputElement? GetControl(NavigationDirection direction, IInputElement? from, bool wrap) => null;
        protected internal override Control? ContainerFromIndex(int index) => ItemsControl?.ContainerFromIndex(index);
        protected internal override IEnumerable<Control>? GetRealizedContainers() => ItemsControl?.GetRealizedContainers();
        protected internal override int IndexFromContainer(Control container) => ItemsControl?.IndexFromContainer(container) ?? -1;

        protected internal override Control? ScrollIntoView(int index)
        {
            ItemsControl?.ScrollIntoView(index);
            return ContainerFromIndex(index);
        }
    }
}
