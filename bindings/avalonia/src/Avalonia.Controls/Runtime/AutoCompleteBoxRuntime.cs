#nullable enable
using System;
using System.Collections.ObjectModel;
using System.Collections.Specialized;
using System.ComponentModel;
using System.Linq;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Avalonia.Collections;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Templates;
using Avalonia.Controls.Utils;
using Avalonia.Data;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Threading;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Controls
{
    /// <summary>FerroUI searches, opens the list and selects. .NET knows what the items are, and has the functions and the list of an application.</summary>
    [FerroHears("FilterMode")]
    public partial class AutoCompleteBox : IFerroElement
    {
        /// <summary>The filters of FerroUI, by their <see cref="AutoCompleteFilterMode"/>.</summary>
        private static readonly AutoCompleteFilterPredicate<string?>?[] s_filters = Enumerable.Range(0, (int)AutoCompleteFilterMode.Custom + 1)
            .Select(static mode => mode is 0 or (int)AutoCompleteFilterMode.Custom ? null : new AutoCompleteFilterPredicate<string?>((search, text) => Matches(mode, search, text))).ToArray();

        public static readonly StyledProperty<AutoCompleteFilterPredicate<string?>?> TextFilterProperty =
            AvaloniaProperty.Register<AutoCompleteBox, AutoCompleteFilterPredicate<string?>?>(nameof(TextFilter), s_filters[(int)AutoCompleteFilterMode.StartsWith]);

        private readonly AvaloniaList<object?> _view = new();
        private ItemsSourceView? _itemsView;
        private ISelectionAdapter? _adapter;
        private object? _selected;
        private bool _isFollowing, _hasOwnTemplate;
        private BindingEvaluator<string?>? _texts;
        private CancellationTokenSource? _population;

        static AutoCompleteBox()
        {
            foreach (var property in new AvaloniaProperty[] { ItemsSourceProperty, SelectedItemProperty, ItemTemplateProperty, ValueMemberBindingProperty, TextFilterProperty, ItemFilterProperty, TextSelectorProperty, ItemSelectorProperty, AsyncPopulatorProperty })
                property.KeepManaged();
            TextChangedEvent.AddClassHandler<AutoCompleteBox>(static (box, e) => box.OnTextChanged(e));
        }

        private static unsafe bool Matches(int mode, string? search, string? text)
        {
            var (first, second) = (search is null ? null : Encoding.UTF8.GetBytes(search), text is null ? null : Encoding.UTF8.GetBytes(text));
            byte none = 0;
            fixed (byte* a = first, b = second) return FerroImports.SearchMatches(mode, first is { Length: 0 } ? &none : a, first?.Length ?? 0, second is { Length: 0 } ? &none : b, second?.Length ?? 0);
        }

        protected override void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            if (handle == 0 || !FerroNative.IsAvailable || FerroObjects.IsTaking) return;
            FerroImports.SearchConnect(handle);
            ShowItems();
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (FerroHandle == 0 || !FerroNative.IsAvailable) return;
            if (change.Property == ItemsSourceProperty) ShowItems();
            else if (change.Property == SelectedItemProperty) Select(change.NewValue);
            else if (change.Property == FilterModeProperty) SetCurrentValue(TextFilterProperty, s_filters[(int)FilterMode]);
            else if (change.Property == TextFilterProperty)
            {
                if (TextFilter is null || TextFilter != s_filters[(int)FilterMode]) Use(FerroSearch.TextFilter, TextFilter);
            }
            else if (change.Property == ItemFilterProperty) Use(FerroSearch.ItemFilter, ItemFilter);
            else if (change.Property == TextSelectorProperty) Use(FerroSearch.TextSelector, TextSelector);
            else if (change.Property == ItemSelectorProperty) Use(FerroSearch.ItemSelector, ItemSelector);
            else if (change.Property == AsyncPopulatorProperty) Use(FerroSearch.Populate, AsyncPopulator);
            else if (change.Property == ItemTemplateProperty)
            {
                _hasOwnTemplate = ItemTemplate is not (null or ValueTemplate);
                FerroElementBridge.SetItemsTemplated(FerroHandle, ItemTemplate != null);
            }
            else if (change.Property == ValueMemberBindingProperty && !_hasOwnTemplate) SetCurrentValue(ItemTemplateProperty, new ValueTemplate(ValueMemberBinding));
        }

        private void Use(FerroSearch function, Delegate? value) => FerroElementBridge.Call(() => FerroImports.SearchFunction(FerroHandle, (int)function, value != null));

        /// <summary>Shows of an item what <see cref="ValueMemberBinding"/> says.</summary>
        private sealed class ValueTemplate(BindingBase? binding) : IDataTemplate
        {
            public bool Match(object? data) => data is not null;

            public Control Build(object? data)
            {
                var shown = new ContentControl();
                if (binding != null) shown.Bind(ContentControl.ContentProperty, binding);
                return shown;
            }
        }

        private void ShowItems()
        {
            if (_itemsView != null) _itemsView.CollectionChanged -= OnItemsChanged;
            _itemsView = ItemsSource is { } source ? ItemsSourceView.GetOrCreate(source) : null;
            if (_itemsView != null) _itemsView.CollectionChanged += OnItemsChanged;
            FerroElementBridge.ItemsReset(FerroHandle, _itemsView?.Count ?? 0);
        }

        private void OnItemsChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            var change = FerroItemsChange.Of(e, _itemsView!.Count);
            LeavingItems.Tell(e.OldItems, () => FerroElementBridge.ItemsChanged(FerroHandle, change));
        }

        private void Select(object? item)
        {
            if (_isFollowing) return;
            int index = item is null ? -1 : _itemsView?.IndexOf(item) is >= 0 and var found ? found : -2;
            FerroElementBridge.Call(() => FerroImports.SelectItem(FerroHandle, index));
        }

        internal override void ElementSelectionChanged(ReadOnlySpan<int> indexes, int added, int removed)
        {
            var before = _selected;
            _selected = added == 0 ? null : indexes[0] >= 0 ? LeavingItems.At(_itemsView, indexes[0]) : SelectedItem;
            bool isFollowing = _isFollowing;
            _isFollowing = true;
            try { SetCurrentValue(SelectedItemProperty, _selected!); }
            finally { _isFollowing = isFollowing; }
            OnSelectionChanged(new SelectionChangedEventArgs(SelectionChangedEvent, before is null ? [] : new[] { before }, _selected is null ? [] : new[] { _selected }) { Source = this });
        }

        /// <summary>The text of an item. The one at -1 is selected, and is not among the items.</summary>
        internal override string? ElementItemText(int index) => FormatValue(index < 0 ? SelectedItem : LeavingItems.At(_itemsView, index));

        internal override ulong ElementBuildItem(int index)
        {
            var item = LeavingItems.At(_itemsView, index);
            if (ItemTemplate?.Build(item) is not { } built) return 0;
            built.DataContext = item;
            AdoptLogicalChild(built);
            return built.EnsureElement();
        }

        int IFerroElement.ElementSearch(FerroSearch what, ReadOnlySpan<byte> text, ReadOnlySpan<int> numbers, Span<byte> reply)
        {
            switch (what)
            {
                case FerroSearch.TextFilter: return TextFilter?.Invoke(Of(text[..numbers[0]]), Of(text[numbers[0]..])) == true ? 1 : 0;
                case FerroSearch.ItemFilter: return ItemFilter?.Invoke(Of(text), LeavingItems.At(_itemsView, numbers[0])!) == true ? 1 : 0;
                case FerroSearch.TextSelector: return FerroElementBridge.Write(TextSelector?.Invoke(Of(text[..numbers[0]]), Of(text[numbers[0]..])), reply);
                case FerroSearch.ItemSelector: return FerroElementBridge.Write(ItemSelector?.Invoke(Of(text), (numbers[0] < 0 ? SelectedItem : LeavingItems.At(_itemsView, numbers[0]))!), reply);
                case FerroSearch.Populate: _ = PopulateAsync(Of(text)); return 0;
                case FerroSearch.Cancel: _population?.Cancel(); return 0;
                case FerroSearch.Populating: return Cancels(new PopulatingEventArgs(Of(text)), OnPopulating);
                case FerroSearch.Populated: OnPopulated(new PopulatedEventArgs(new ReadOnlyCollection<object?>(_view))); return 0;
                case FerroSearch.Opening: return Cancels(new CancelEventArgs(), OnDropDownOpening);
                case FerroSearch.Opened: OnDropDownOpened(EventArgs.Empty); return 0;
                case FerroSearch.Closing: return Cancels(new CancelEventArgs(), OnDropDownClosing);
                case FerroSearch.Closed: OnDropDownClosed(EventArgs.Empty); return 0;
                case FerroSearch.View:
                    var view = new object?[numbers.Length];
                    for (int i = 0; i < view.Length; i++) view[i] = LeavingItems.At(_itemsView, numbers[i]);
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

        private async Task PopulateAsync(string search)
        {
            using var population = _population = new CancellationTokenSource();
            try
            {
                var found = (await AsyncPopulator!(search, population.Token)).ToList();
                await Dispatcher.UIThread.InvokeAsync(() =>
                {
                    if (population.IsCancellationRequested) return;
                    SetCurrentValue(ItemsSourceProperty, found);
                    PopulateComplete();
                });
            }
            catch (TaskCanceledException) { }
            finally
            {
                if (_population == population)
                {
                    _population = null;
                    Dispatcher.UIThread.Post(() => FerroImports.SearchPopulated(FerroHandle));
                }
            }
        }

        protected override void OnApplyTemplate(TemplateAppliedEventArgs e)
        {
            if (Template != null) SelectionAdapter = GetSelectionAdapterPart(e.NameScope);
            base.OnApplyTemplate(e);
        }

        protected virtual ISelectionAdapter? GetSelectionAdapterPart(INameScope nameScope)
            => nameScope.Find<SelectingItemsControl>("PART_SelectingItemsControl") is { } selector ? selector as ISelectionAdapter ?? new SelectingItemsControlSelectionAdapter(selector) : nameScope.Find<Control>("PART_SelectionAdapter") as ISelectionAdapter;

        /// <summary>The list of a template of .NET.</summary>
        protected ISelectionAdapter? SelectionAdapter
        {
            get => _adapter;
            set
            {
                if (_adapter is { } before)
                {
                    before.SelectionChanged -= OnAdapterSelectionChanged;
                    before.Commit -= OnAdapterCommit;
                    before.Cancel -= OnAdapterCancel;
                    before.ItemsSource = null;
                }
                _adapter = value;
                if (value != null)
                {
                    value.SelectionChanged += OnAdapterSelectionChanged;
                    value.Commit += OnAdapterCommit;
                    value.Cancel += OnAdapterCancel;
                }
                FerroElementBridge.Call(() => FerroImports.SearchList(FerroHandle, value != null));
                if (value != null) value.ItemsSource = _view;
            }
        }

        private void OnAdapterSelectionChanged(object? sender, SelectionChangedEventArgs e) => FerroElementBridge.Call(() => FerroImports.SearchListEvent(FerroHandle, 0));
        private void OnAdapterCommit(object? sender, RoutedEventArgs e) => FerroElementBridge.Call(() => FerroImports.SearchListEvent(FerroHandle, 1));
        private void OnAdapterCancel(object? sender, RoutedEventArgs e) => FerroElementBridge.Call(() => FerroImports.SearchListEvent(FerroHandle, 2));

        protected virtual string? FormatValue(object? value)
        {
            if (ValueMemberBinding is not { } binding) return value?.ToString() ?? "";
            (_texts ??= new()).UpdateBinding(binding);
            var text = _texts.Evaluate(value) ?? "";
            _texts.ClearDataContext();
            return text;
        }

        [Obsolete($"Use {nameof(IsKeyboardFocusWithin)} instead.")]
        protected bool HasFocus() => IsKeyboardFocusWithin;

        protected virtual void OnPopulating(PopulatingEventArgs e) => Populating?.Invoke(this, e);
        protected virtual void OnPopulated(PopulatedEventArgs e) => Populated?.Invoke(this, e);
        protected virtual void OnSelectionChanged(SelectionChangedEventArgs e) => RaiseEvent(e);
        protected virtual void OnDropDownOpening(CancelEventArgs e) => DropDownOpening?.Invoke(this, e);
        protected virtual void OnDropDownOpened(EventArgs e) => DropDownOpened?.Invoke(this, e);
        protected virtual void OnDropDownClosing(CancelEventArgs e) => DropDownClosing?.Invoke(this, e);
        protected virtual void OnDropDownClosed(EventArgs e) => DropDownClosed?.Invoke(this, e);
    }
}
