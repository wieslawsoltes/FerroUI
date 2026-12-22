#nullable enable
using System.Collections.ObjectModel;
using System.Threading;

namespace Avalonia.Controls
{
    /// <summary>FerroUI searches, opens the list and selects. .NET knows what the items are, and has the functions and the list of an application.</summary>
    public partial class AutoCompleteBox
    {
        public static readonly StyledProperty<AutoCompleteFilterPredicate<string?>?> TextFilterProperty =
            AvaloniaProperty.Register<AutoCompleteBox, AutoCompleteFilterPredicate<string?>?>(nameof(TextFilter), AutoCompleteSearch.GetFilter(AutoCompleteFilterMode.StartsWith));

        private readonly AvaloniaList<object?> _view = new();
        private ItemsSourceView? _itemsView;
        private IList? _leaving;
        private object? _selected;
        private bool _isFollowing;
        private CancellationTokenSource? _population;

        static AutoCompleteBox()
        {
            foreach (var property in new AvaloniaProperty[] { ItemsSourceProperty, SelectedItemProperty, ItemTemplateProperty, ValueMemberBindingProperty, TextFilterProperty, ItemFilterProperty, TextSelectorProperty, ItemSelectorProperty, AsyncPopulatorProperty })
                property.KeepManaged();
            TextChangedEvent.AddClassHandler<AutoCompleteBox>(static (box, e) => box.OnTextChanged(e));
        }

        protected override void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            if (FerroObjects.IsTaking) return;
            FerroImports.SearchConnect(handle);
            ShowItems();
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == ItemsSourceProperty) ShowItems();
            else if (change.Property == SelectedItemProperty) Select(change.NewValue);
            else if (change.Property == FilterModeProperty) SetCurrentValue(TextFilterProperty, AutoCompleteSearch.GetFilter(FilterMode));
            // FerroUI has the filters of the modes itself.
            else if (change.Property == TextFilterProperty) { if (TextFilter is null || TextFilter != AutoCompleteSearch.GetFilter(FilterMode)) Use(FerroSearch.TextFilter, TextFilter); }
            else if (change.Property == ItemFilterProperty) Use(FerroSearch.ItemFilter, ItemFilter);
            else if (change.Property == TextSelectorProperty) Use(FerroSearch.TextSelector, TextSelector);
            else if (change.Property == ItemSelectorProperty) Use(FerroSearch.ItemSelector, ItemSelector);
            else if (change.Property == AsyncPopulatorProperty) Use(FerroSearch.Populate, AsyncPopulator);
            else if (change.Property == ItemTemplateProperty)
            {
                OnItemTemplatePropertyChanged(change);
                FerroElementBridge.SetItemsTemplated(FerroHandle, ItemTemplate != null);
            }
            else if (change.Property == ValueMemberBindingProperty) OnValueMemberBindingChanged(ValueMemberBinding);
        }

        private void Use(FerroSearch function, Delegate? value) => FerroElementBridge.Call(() => FerroImports.SearchFunction(FerroHandle, (int)function, value != null));

        private void ShowItems()
        {
            if (_itemsView != null) _itemsView.CollectionChanged -= OnItemsChanged;
            _itemsView = ItemsSource is { } source ? ItemsSourceView.GetOrCreate(source) : null;
            if (_itemsView != null) _itemsView.CollectionChanged += OnItemsChanged;
            FerroElementBridge.ItemsReset(FerroHandle, _itemsView?.Count ?? 0);
        }

        private void OnItemsChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            _leaving = e.OldItems;
            try { FerroElementBridge.ItemsChanged(FerroHandle, FerroItemsChange.Of(e, _itemsView!.Count)); }
            finally { _leaving = null; }
        }

        private object? ItemAt(int place) => ItemsControl.ItemOf(_itemsView, _leaving, place);

        private void Select(object? item)
        {
            if (_isFollowing) return;
            // One that is not among the items is selected too.
            int index = item is null ? -1 : _itemsView?.IndexOf(item) is >= 0 and var found ? found : -2;
            FerroElementBridge.Call(() => FerroImports.SearchSelect(FerroHandle, index));
        }

        internal override void ElementSelectionChanged(int what, ReadOnlySpan<int> joined, int joinedRanges, ReadOnlySpan<int> left, int leftRanges, int flags)
        {
            var (before, isFollowing) = (_selected, _isFollowing);
            _selected = joinedRanges == 0 ? null : joined[0] >= 0 ? ItemAt(joined[0]) : SelectedItem;
            _isFollowing = true;
            try { SetCurrentValue(SelectedItemProperty, _selected!); }
            finally { _isFollowing = isFollowing; }
            OnSelectionChanged(new SelectionChangedEventArgs(SelectionChangedEvent, before is null ? [] : new[] { before }, _selected is null ? [] : new[] { _selected }) { Source = this });
        }

        /// <summary>The text of an item. The one at -1 is selected, and is not among the items.</summary>
        internal override int ElementItemText(int index, Span<byte> text) => FerroElementBridge.Write(FormatValue(index < 0 ? SelectedItem : ItemAt(index)), text);

        internal override ulong ElementBuildItem(int index)
        {
            var item = ItemAt(index);
            if (ItemTemplate?.Build(item) is not { } built) return 0;
            built.DataContext = item;
            Keep(built);
            return built.FerroHandle;
        }

        internal override int ElementSearch(int what, ReadOnlySpan<byte> text, ReadOnlySpan<int> numbers, Span<byte> reply)
        {
            switch ((FerroSearch)what)
            {
                case FerroSearch.TextFilter: return TextFilter?.Invoke(Of(text[..numbers[0]]), Of(text[numbers[0]..])) == true ? 1 : 0;
                case FerroSearch.ItemFilter: return ItemFilter?.Invoke(Of(text), ItemAt(numbers[0])!) == true ? 1 : 0;
                case FerroSearch.TextSelector: return FerroElementBridge.Write(TextSelector?.Invoke(Of(text[..numbers[0]]), Of(text[numbers[0]..])), reply);
                case FerroSearch.ItemSelector: return FerroElementBridge.Write(ItemSelector?.Invoke(Of(text), (numbers[0] < 0 ? SelectedItem : ItemAt(numbers[0]))!), reply);
                case FerroSearch.Populate: _ = Populate(Of(text)); return 0;
                case FerroSearch.Cancel: _population?.Cancel(); return 0;
                case FerroSearch.Populating: return Cancels(new PopulatingEventArgs(Of(text)), OnPopulating);
                case FerroSearch.Populated: OnPopulated(new PopulatedEventArgs(new ReadOnlyCollection<object?>(_view))); return 0;
                case FerroSearch.Opening: return Cancels(new CancelEventArgs(), OnDropDownOpening);
                case FerroSearch.Opened: OnDropDownOpened(EventArgs.Empty); return 0;
                case FerroSearch.Closing: return Cancels(new CancelEventArgs(), OnDropDownClosing);
                case FerroSearch.Closed: OnDropDownClosed(EventArgs.Empty); return 0;
                case FerroSearch.View:
                    object?[] view = [.. numbers.ToArray().Select(ItemAt)];
                    _view.Clear();
                    _view.AddRange(view);
                    return 0;
                case FerroSearch.Selected: return _adapter?.SelectedItem is { } selected ? _view.IndexOf(selected) : -1;
                case FerroSearch.Select:
                    if (_adapter != null) _adapter.SelectedItem = numbers[0] >= 0 ? _view[numbers[0]] : null;
                    return 0;
                case FerroSearch.Key:
                    var key = new KeyEventArgs { RoutedEvent = KeyDownEvent, Source = this, Key = (Key)numbers[0], KeyModifiers = (KeyModifiers)numbers[1] };
                    _adapter?.HandleKeyDown(key);
                    return key.Handled ? 1 : 0;
                default: return 0;
            }
        }

        private static string Of(ReadOnlySpan<byte> text) => Encoding.UTF8.GetString(text);

        private static int Cancels<T>(T args, Action<T> raise) where T : CancelEventArgs
        {
            raise(args);
            return args.Cancel ? 1 : 0;
        }

        private async Task Populate(string search)
        {
            using var population = _population = new CancellationTokenSource();
            try { await PopulateAsync(search, population.Token); }
            finally
            {
                if (_population == population) Dispatcher.UIThread.Post(() => FerroImports.SearchPopulated(FerroHandle));
                if (_population == population) _population = null;
            }
        }

        protected override void OnApplyTemplate(TemplateAppliedEventArgs e)
        {
            if (Template != null) SelectionAdapter = GetSelectionAdapterPart(e.NameScope);
            base.OnApplyTemplate(e);
        }

        // What happens to the list of a template of .NET.
        private void OnAdapterSelectionChanged(object? sender, SelectionChangedEventArgs e) => TellList(0);
        private void OnAdapterSelectionComplete(object? sender, RoutedEventArgs e) => TellList(1);
        private void OnAdapterSelectionCanceled(object? sender, RoutedEventArgs e) => TellList(2);
        private void TellList(int what) => FerroElementBridge.Call(() => FerroImports.SearchListEvent(FerroHandle, what));
    }
}
