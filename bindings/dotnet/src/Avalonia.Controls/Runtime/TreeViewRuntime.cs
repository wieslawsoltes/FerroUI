namespace Avalonia.Controls
{
    /// <summary>FerroUI selects and expands. .NET knows what the items are, and has the lists of them.</summary>
    public partial class TreeView
    {
        /// <summary>What changes here follows FerroUI, or is being told to it.</summary>
        private bool _isFollowing;

        internal sealed override void ElementTreeSelectionChanged(FerroRoom<nint> owners, FerroRoom<int> places, int added, int removed)
        {
            var items = new object?[added + (removed < 0 ? -1 - removed : removed)];
            for (int i = 0; i < items.Length; i++) items[i] = (FerroElementBridge.ElementOfData(owners[places[i * 2]]) as ItemsControl)?.ItemAt(places[i * 2 + 1]);
            var gone = removed < 0 ? [.. SelectedItems.Cast<object?>().Except(items)] : items[added..];
            Follow(items[..added], gone);
            RaiseEvent(new SelectionChangedEventArgs(SelectingItemsControl.SelectionChangedEvent, gone, items[..added]) { Source = this });
        }

        /// <summary>The list, and the first item of it, are what FerroUI has selected.</summary>
        private void Follow(object?[] selected, object?[] deselected)
        {
            (var isFollowing, _isFollowing) = (_isFollowing, true);
            foreach (var item in deselected) SelectedItems.Remove(item);
            foreach (var item in selected) if (!(SelectedItems is [.., var last] && Equals(last, item)) && !SelectedItems.Contains(item)) SelectedItems.Add(item);
            SetCurrentValue(SelectedItemProperty, SelectedItems.Count > 0 ? SelectedItems[0]! : null!);
            _isFollowing = isFollowing;
        }

        private void OnSelectedItemsChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            if (e.Action == NotifyCollectionChangedAction.Reset) Select((IList)sender!, null);
            else if (e.Action != NotifyCollectionChangedAction.Move) Select(e.NewItems ?? Array.Empty<object>(), e.OldItems ?? Array.Empty<object>());
        }

        /// <summary>Selects items instead of <paramref name="others"/>, or of all that are selected. An item without a row is selected when it gets one.</summary>
        private void Select(IList? items, IList? others)
        {
            if (_isFollowing || items is null) return;
            _isFollowing = true;
            try
            {
                var (wanted, left) = (items.Cast<object?>().ToArray(), RowsOf(others));
                FerroCalls.TreeSelect(FerroHandle, [.. left, .. RowsOf(wanted)], others is null ? -1 : left.Length);
                Follow(wanted, []);
            }
            finally { _isFollowing = false; }
        }

        /// <summary>The rows of items. An item may be its own row, also one FerroUI has not shown yet.</summary>
        private ulong[] RowsOf(IList? items) => items is null ? [] : items.Cast<object?>().Select(item => item as TreeViewItem ?? (item is null ? null : TreeContainerFromItem(item) as TreeViewItem)).OfType<TreeViewItem>().Select(static row => row.FerroHandle).ToArray();

        protected internal override void ContainerForItemPreparedOverride(Control container, object? item, int index)
        {
            base.ContainerForItemPreparedOverride(container, item, index);
            if (SelectedItems.Contains(item)) container.SetCurrentValue(SelectingItemsControl.IsSelectedProperty, true);
        }
    }
}
