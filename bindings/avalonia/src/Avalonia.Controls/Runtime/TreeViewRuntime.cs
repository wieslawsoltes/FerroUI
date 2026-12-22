#nullable enable
namespace Avalonia.Controls
{
    /// <summary>FerroUI selects and expands. .NET knows what the items are, and has the lists of them.</summary>
    public partial class TreeView
    {
        /// <summary>What changes here follows FerroUI, or is being told to it.</summary>
        private bool _isFollowing;

        /// <summary>What an application overrides of selecting by an event.</summary>
        internal override bool ByEvent(FerroByEvent what, Visual of, RoutedEventArgs e) => what == FerroByEvent.Selects ? UpdateSelectionFromEvent((Control)of, e)
            : e is KeyEventArgs key ? ShouldTriggerSelection(of, key) : ShouldTriggerSelection(of, (PointerEventArgs)e);

        static TreeView()
        {
            SelectedItemProperty.KeepManaged();
            SelectedItemsProperty.KeepManaged();
        }

        internal override void ElementTreeSelectionChanged(ReadOnlySpan<nint> owners, ReadOnlySpan<int> places, int added, int removed)
        {
            var items = new object?[added + removed];
            for (int i = 0; i < items.Length; i++) items[i] = (FerroElementBridge.ElementOfData(owners[places[i * 2]]) as ItemsControl)?.ItemAt(places[i * 2 + 1]);
            var (selected, deselected, isFollowing) = (items[..added], items[added..], _isFollowing);
            _isFollowing = true;
            foreach (var item in deselected) SelectedItems.Remove(item);
            foreach (var item in selected) if (!SelectedItems.Contains(item)) SelectedItems.Add(item);
            ShowSelectedItem();
            _isFollowing = isFollowing;
            RaiseEvent(new SelectionChangedEventArgs(SelectingItemsControl.SelectionChangedEvent, deselected, selected) { Source = this });
        }

        private void ShowSelectedItem() => SetCurrentValue(SelectedItemProperty, SelectedItems.Count > 0 ? SelectedItems[0]! : null!);

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == SelectedItemProperty) Select(change.NewValue is { } item ? new[] { item } : [], others: null);
            else if (change.Property == SelectedItemsProperty)
            {
                if (change.OldValue is INotifyCollectionChanged before) before.CollectionChanged -= OnSelectedItemsChanged;
                if (change.NewValue is INotifyCollectionChanged now) now.CollectionChanged += OnSelectedItemsChanged;
                if (change.NewValue is IList items) Select(items, others: null);
            }
        }

        private void OnSelectedItemsChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            if (e.Action == NotifyCollectionChangedAction.Reset) Select((IList)sender!, others: null);
            else if (e.Action != NotifyCollectionChangedAction.Move) Select(e.NewItems ?? Array.Empty<object>(), e.OldItems ?? Array.Empty<object>());
        }

        /// <summary>Selects items instead of <paramref name="others"/>, or of all that are selected. An item without a container is selected when it gets one.</summary>
        private void Select(IList items, IList? others)
        {
            if (_isFollowing) return;
            _isFollowing = true;
            try
            {
                var wanted = items.Cast<object?>().ToArray();
                if (others is null) UnselectAll();
                foreach (var item in others ?? Array.Empty<object>()) if (ContainerOf(item) is { } container) container.IsSelected = false;
                foreach (var item in wanted)
                {
                    if (ContainerOf(item) is { } container) container.IsSelected = true;
                    if (!SelectedItems.Contains(item)) SelectedItems.Add(item);
                }
                ShowSelectedItem();
            }
            finally { _isFollowing = false; }
        }

        /// <summary>An item may be its own container, also one FerroUI has not shown yet.</summary>
        private TreeViewItem? ContainerOf(object? item) => item as TreeViewItem ?? (item is null ? null : TreeContainerFromItem(item) as TreeViewItem);

        internal override void ElementContainerPrepared(nint place, int index)
        {
            base.ElementContainerPrepared(place, index);
            Select(At(place), ItemAt(index));
        }

        internal void Select(AvaloniaObject? container, object? item)
        {
            if (container is TreeViewItem shown && SelectedItems.Contains(item)) shown.IsSelected = true;
        }
    }

    public partial class TreeViewItem
    {
        private TreeView EnsureTreeView() => this.FindLogicalAncestorOfType<TreeView>() ?? throw new InvalidOperationException("The TreeViewItem is not part of a TreeView.");

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == IsExpandedProperty) RaiseEvent(new RoutedEventArgs(change.GetNewValue<bool>() ? ExpandedEvent : CollapsedEvent, this));
        }

        internal override void ElementContainerPrepared(nint place, int index)
        {
            base.ElementContainerPrepared(place, index);
            this.FindLogicalAncestorOfType<TreeView>()?.Select(At(place), ItemAt(index));
        }
    }
}
