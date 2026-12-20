#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.Specialized;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.VisualTree;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Controls
{
    /// <summary>FerroUI selects and expands. .NET knows what the items are, and has the lists of them.</summary>
    public partial class TreeView : IFerroElement
    {
        private bool _isFollowing;

        static TreeView()
        {
            SelectedItemProperty.KeepManaged();
            SelectedItemsProperty.KeepManaged();
        }

        private void Follow(Action change)
        {
            if (_isFollowing) return;
            _isFollowing = true;
            try { change(); }
            finally { _isFollowing = false; }
        }

        void IFerroElement.ElementTreeSelectionChanged(ReadOnlySpan<nint> owners, ReadOnlySpan<int> places, int added, int removed)
        {
            var (selected, deselected) = (new object?[added], new object?[removed]);
            for (int i = 0; i < added + removed; i++)
            {
                var items = owners.Length > 0 ? (FerroElementBridge.ElementOfData(owners[places[i * 2]]) as ItemsControl)?.ItemsView : null;
                (i < added ? selected : deselected)[i < added ? i : i - added] = LeavingItems.At(items, places[i * 2 + 1]);
            }
            bool isFollowing = _isFollowing;
            _isFollowing = true;
            try
            {
                foreach (var item in deselected) SelectedItems.Remove(item);
                foreach (var item in selected) if (!SelectedItems.Contains(item)) SelectedItems.Add(item);
                SetCurrentValue(SelectedItemProperty, SelectedItems.Count > 0 ? SelectedItems[0]! : null!);
            }
            finally { _isFollowing = isFollowing; }
            RaiseEvent(new SelectionChangedEventArgs(SelectingItemsControl.SelectionChangedEvent, deselected, selected) { Source = this });
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == SelectedItemProperty) Follow(() => Select(change.NewValue is { } item ? new[] { item } : [], others: null));
            else if (change.Property == SelectedItemsProperty)
            {
                if (change.OldValue is INotifyCollectionChanged before) before.CollectionChanged -= OnSelectedItemsChanged;
                if (change.NewValue is INotifyCollectionChanged now) now.CollectionChanged += OnSelectedItemsChanged;
                if (change.NewValue is IList items) Follow(() => Select(items, others: null));
            }
        }

        private void OnSelectedItemsChanged(object? sender, NotifyCollectionChangedEventArgs e) => Follow(() =>
        {
            if (e.Action == NotifyCollectionChangedAction.Reset) Select((IList)sender!, others: null);
            else if (e.Action != NotifyCollectionChangedAction.Move) Select(e.NewItems ?? Array.Empty<object>(), e.OldItems ?? Array.Empty<object>());
        });

        /// <summary>Selects items instead of <paramref name="others"/>, or of all that are selected. An item without a container is selected when it gets one.</summary>
        private void Select(IList items, IList? others)
        {
            var wanted = new object?[items.Count];
            items.CopyTo(wanted, 0);
            if (others is null) UnselectAll();
            foreach (var item in others ?? Array.Empty<object>()) if (ContainerOf(item) is { } container) container.IsSelected = false;
            foreach (var item in wanted)
            {
                if (ContainerOf(item) is { } container) container.IsSelected = true;
                if (!SelectedItems.Contains(item)) SelectedItems.Add(item);
            }
            SetCurrentValue(SelectedItemProperty, SelectedItems.Count > 0 ? SelectedItems[0]! : null!);
        }

        internal override void ElementContainerPrepared(Visual? element, int index)
        {
            base.ElementContainerPrepared(element, index);
            ShowSelected(this, element);
        }

        internal static void ShowSelected(Control parent, Visual? element)
        {
            if (element is TreeViewItem container && parent.FindAncestorOfType<TreeView>(includeSelf: true) is { } tree && tree.SelectedItems.Contains(tree.TreeItemFromContainer(container))) container.IsSelected = true;
        }

        /// <summary>An item may be its own container, also one FerroUI has not shown yet.</summary>
        private TreeViewItem? ContainerOf(object? item) => item as TreeViewItem ?? (item is null ? null : TreeContainerFromItem(item) as TreeViewItem);

        public Control? TreeContainerFromItem(object item)
        {
            foreach (var container in GetRealizedTreeContainers())
                if (ReferenceEquals(container, item) || Equals(TreeItemFromContainer(container), item)) return container;
            return null;
        }

        public object? TreeItemFromContainer(Control container) => ItemsControlFromItemContainer(container)?.ItemFromContainer(container);

        protected TreeViewItem? GetContainerFromEventSource(object? eventSource) => (eventSource as Visual)?.FindAncestorOfType<TreeViewItem>(includeSelf: true);

        protected virtual bool ShouldTriggerSelection(Visual selectable, PointerEventArgs eventArgs) => ItemSelectionEventTriggers.ShouldTriggerSelection(selectable, eventArgs);
        protected virtual bool ShouldTriggerSelection(Visual selectable, KeyEventArgs eventArgs) => ItemSelectionEventTriggers.ShouldTriggerSelection(selectable, eventArgs);

        public virtual bool UpdateSelectionFromEvent(Control container, RoutedEventArgs eventArgs)
        {
            if (eventArgs.Handled || !(eventArgs is PointerEventArgs pointer ? ShouldTriggerSelection(container, pointer) : eventArgs is KeyEventArgs key && ShouldTriggerSelection(container, key))) return false;
            UpdateSelectionFromContainer(container, true, ItemSelectionEventTriggers.HasRangeSelectionModifier(container, eventArgs), ItemSelectionEventTriggers.HasToggleSelectionModifier(container, eventArgs),
                eventArgs is PointerEventArgs { Properties.IsRightButtonPressed: true });
            return eventArgs.Handled = true;
        }

        protected bool UpdateSelectionFromEventSource(object? eventSource, bool select = true, bool rangeModifier = false, bool toggleModifier = false, bool rightButton = false)
        {
            if (GetContainerFromEventSource(eventSource) is not { } container) return false;
            UpdateSelectionFromContainer(container, select, rangeModifier, toggleModifier, rightButton);
            return true;
        }
    }

    [global::FerroUI.Avalonia.Interop.FerroHears("IsExpanded", "IsSelected")]
    public partial class TreeViewItem
    {
        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == IsExpandedProperty) RaiseEvent(new RoutedEventArgs(change.GetNewValue<bool>() ? ExpandedEvent : CollapsedEvent, this));
        }

        internal override void ElementContainerPrepared(Visual? element, int index)
        {
            base.ElementContainerPrepared(element, index);
            TreeView.ShowSelected(this, element);
        }
    }
}
