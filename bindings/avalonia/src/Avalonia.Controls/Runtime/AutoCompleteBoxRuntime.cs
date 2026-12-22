#nullable enable
using System.Collections.ObjectModel;

namespace Avalonia.Controls
{
    /// <summary>FerroUI searches, opens the list and selects. .NET knows what the items are, and has the functions and the list of an application.</summary>
    public partial class AutoCompleteBox
    {
        /// <summary>The items that were found, for the list of an application.</summary>
        private readonly AvaloniaList<object?> _view = new();
        private ItemsSourceView? _itemsView;
        private object? _selected;
        private bool _isFollowing;

        /// <summary>The filters of the modes, which FerroUI has itself.</summary>
        private static readonly AutoCompleteFilterPredicate<string?>?[] s_filters = new AutoCompleteFilterPredicate<string?>?[(int)AutoCompleteFilterMode.Custom];
        private static AutoCompleteFilterPredicate<string?>? FilterOf(AutoCompleteFilterMode mode) => mode is AutoCompleteFilterMode.None or AutoCompleteFilterMode.Custom ? null
            : s_filters[(int)mode] ??= (search, text) => search != null && text != null && FerroImports.SearchMatches((int)mode, Encoding.UTF8.GetBytes(search), Encoding.UTF8.GetBytes(text));

        private void UseFilter(Delegate? filter) { if (filter is null || !filter.Equals(FilterOf(FilterMode))) Use(FerroSearch.TextFilter, filter); }
        private void Use(FerroSearch function, Delegate? value) => FerroCalls.SearchFunction(FerroHandle, (int)function, value != null);

        private void ShowItems(IEnumerable? source)
        {
            if (_itemsView != null) _itemsView.CollectionChanged -= OnItemsChanged;
            _itemsView = source is null ? null : ItemsSourceView.GetOrCreate(source);
            if (_itemsView != null) _itemsView.CollectionChanged += OnItemsChanged;
            FerroElementBridge.ItemsChanged(FerroHandle, null, _itemsView?.Count ?? 0);
        }

        private void OnItemsChanged(object? sender, NotifyCollectionChangedEventArgs e) => FerroElementBridge.ItemsChanged(FerroHandle, e, _itemsView!.Count);

        /// <summary>The item at a place. One that is selected and is not among the items is at -1.</summary>
        internal override object? ItemAt(int place) => place < 0 ? SelectedItem : ItemsControl.ItemOf(_itemsView, null, place);

        private void Select(object? item)
        {
            if (!_isFollowing) FerroCalls.SearchSelect(FerroHandle, item is null ? -1 : _itemsView?.IndexOf(item) is >= 0 and var found ? found : -2);
        }

        internal override void ElementSelectionChanged(int what, ReadOnlySpan<int> joined, int joinedRanges, ReadOnlySpan<int> left, int leftRanges, int flags)
        {
            var (before, isFollowing) = (_selected, _isFollowing);
            _selected = joinedRanges == 0 ? null : ItemAt(joined[0]);
            _isFollowing = true;
            try { SetCurrentValue(SelectedItemProperty, _selected!); }
            finally { _isFollowing = isFollowing; }
            OnSelectionChanged(new SelectionChangedEventArgs(SelectionChangedEvent, before is null ? [] : new[] { before }, _selected is null ? [] : new[] { _selected }) { Source = this });
        }

        private ReadOnlyCollection<object?> Found => new(_view);
        private void Find(ReadOnlySpan<int> places)
        {
            object?[] found = [.. places.ToArray().Select(ItemAt)];
            _view.Clear();
            _view.AddRange(found);
        }

        // The list of a template of .NET: what FerroUI asks it, and what happens to it.
        private int SelectedInList() => _adapter?.SelectedItem is { } selected ? _view.IndexOf(selected) : -1;
        private void SelectInList(int place) { if (_adapter != null) _adapter.SelectedItem = place < 0 ? null : _view[place]; }
        private bool GiveKey(ReadOnlySpan<int> pressed)
        {
            var key = new KeyEventArgs { RoutedEvent = KeyDownEvent, Source = this, Key = (Key)pressed[0], KeyModifiers = (KeyModifiers)pressed[1] };
            _adapter?.HandleKeyDown(key);
            return key.Handled;
        }

        private void OnAdapterSelectionChanged(object? sender, SelectionChangedEventArgs e) => FerroCalls.SearchListEvent(FerroHandle, 0);
        private void OnAdapterSelectionComplete(object? sender, RoutedEventArgs e) => FerroCalls.SearchListEvent(FerroHandle, 1);
        private void OnAdapterSelectionCanceled(object? sender, RoutedEventArgs e) => FerroCalls.SearchListEvent(FerroHandle, 2);

        protected override void OnApplyTemplate(TemplateAppliedEventArgs e)
        {
            if (Template is not (null or Templates.FerroTemplate)) SelectionAdapter = GetSelectionAdapterPart(e.NameScope);
            base.OnApplyTemplate(e);
        }
    }
}
