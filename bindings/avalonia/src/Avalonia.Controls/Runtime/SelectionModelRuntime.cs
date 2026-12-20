#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.ComponentModel;
using System.Linq;
using Avalonia.Collections;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Selection;
using Avalonia.Data;
using Avalonia.VisualTree;
using FerroUI.Avalonia.Interop;
using FerroAbi = global::FerroUI.Abi.Avalonia_Controls.FerroAbi;

namespace Avalonia.Controls
{
    public partial class ListBox
    {
        public new static readonly DirectProperty<SelectingItemsControl, IList?> SelectedItemsProperty = SelectingItemsControl.SelectedItemsProperty;
        public new static readonly DirectProperty<SelectingItemsControl, ISelectionModel> SelectionProperty = SelectingItemsControl.SelectionProperty;

        public new IList? SelectedItems { get => base.SelectedItems; set => base.SelectedItems = value; }
        public new ISelectionModel Selection { get => base.Selection; set => base.Selection = value; }
        private IScrollable? _scroll;

        /// <summary>The scroll viewer in the template, also in one of FerroUI.</summary>
        public IScrollable? Scroll => Template is null ? this.FindDescendantOfType<ScrollViewer>() : _scroll;

        protected override void OnApplyTemplate(TemplateAppliedEventArgs e)
        {
            base.OnApplyTemplate(e);
            if (Template is null) return;
            var before = _scroll;
            _scroll = e.NameScope.Find<IScrollable>("PART_ScrollViewer");
            RaisePropertyChanged(ScrollProperty, before, _scroll);
        }
    }

    /// <summary>The items that leave a list with the change FerroUI is being told: it names them by their places among them.</summary>
    internal static class LeavingItems
    {
        [ThreadStatic] private static IList? s_items;


        public static void Tell(IList? items, Action change)
        {
            var before = s_items;
            s_items = items;
            try { change(); }
            finally { s_items = before; }
        }

        /// <summary>The item FerroUI gives an index.</summary>
        public static object? At(IList? items, int index)
            => index >= 0 ? index < items?.Count ? items[index] : null : s_items is { } leaving && -1 - index is >= 0 and var place && place < leaving.Count ? leaving[place] : null;
    }
}

namespace Avalonia.Controls.Selection
{
    public abstract partial class SelectionNodeBase<T>
    {
        private IEnumerable? _source;

        protected IEnumerable? Source { get => _source; set => SetSource(value); }

        private protected virtual void SetSource(IEnumerable? value)
        {
            if (ItemsView is { } before) before.CollectionChanged -= OnItemsChanged;
            _source = value;
            ItemsView = value is null ? null : ItemsSourceView.GetOrCreate<T>(value);
            if (ItemsView is { } now) now.CollectionChanged += OnItemsChanged;
        }

        private void OnItemsChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            OnSourceCollectionChangeStarted();
            OnSourceCollectionChanged(e);
            OnSourceCollectionChangeFinished();
        }
    }

    /// <summary>A model of any type of items, for the control that gets it.</summary>
    internal interface IFerroSelection
    {
        void GiveTo(SelectingItemsControl control);
    }

    /// <summary>FerroUI selects, and follows the items; what they are is known here.</summary>
    public partial class SelectionModel<T> : IFerroModel, IFerroSelection
    {
        public partial struct BatchUpdateOperation
        {
            private SelectionModel<T>? _owner;

            public BatchUpdateOperation(SelectionModel<T> owner) => (_owner = owner).BeginBatchUpdate();

            public void Dispose()
            {
                _owner?.EndBatchUpdate();
                _owner = null;
            }
        }

        private static readonly string[] s_names = [nameof(SelectedIndex), nameof(SelectedIndexes), nameof(SelectedItem), nameof(SelectedItems), nameof(AnchorIndex), nameof(Count), nameof(SingleSelect), nameof(Source)];

        private readonly FerroModel _model;
        private bool _isOfControl;
        private (bool Is, T? Item) _wanted;
        /// <summary>The items from before while others come.</summary>
        private System.Runtime.CompilerServices.StrongBox<ItemsSourceView<T>?>? _former;
        private IReadOnlyList<IndexRange>? _ranges;
        private EventHandler<SelectionModelSelectionChangedEventArgs>? _selectionChanged;

        public SelectionModel()
        {
            RangesEnabled = true;
            _model = new FerroModel(this);
        }

        /// <summary>The model of a control.</summary>
        internal SelectionModel(SelectingItemsControl control)
        {
            _isOfControl = true;
            _model = new FerroModel(this, control.EnsureElement());
            SetSource(control.ItemsView);
        }

        internal ulong FerroHandle => _model.Handle;
        internal void Select(int[] ranges, int selectedIndex, int anchor) => _model.Set(ranges, selectedIndex, anchor);
        internal IReadOnlyList<IndexRange> Ranges => _ranges ??= RangesOf(_model.Ranges());

        public new IEnumerable? Source { get => base.Source; set => base.Source = value; }

        private protected override void SetSource(IEnumerable? value)
        {
            if (ReferenceEquals(base.Source, value)) return;
            _former = new(ItemsView);
            base.SetSource(value);
            if (!_isOfControl) LeavingItems.Tell(_former.Value, () => _model.SetSource(ItemsView?.Count ?? -1));
            _former = null;
            if (!_wanted.Is || ItemsView is null) return;
            var item = _wanted.Item;
            _wanted = default;
            SelectedItem = item;
        }

        /// <summary>The control has the model from now on, and tells FerroUI of its items.</summary>
        void IFerroSelection.GiveTo(SelectingItemsControl control)
        {
            if (Source is { } own && !ReferenceEquals(ItemsView!.Source, control.ItemsView.Source)) throw new ArgumentException("The supplied ISelectionModel already has an assigned Source but this collection is different to the Items on the control.");
            _isOfControl = true;
            _model.GiveTo(control.EnsureElement());
            SetSource(control.ItemsView.Source);
        }

        public T? SelectedItem
        {
            get => ItemsView is null ? _wanted.Item : SelectedIndex is >= 0 and var index && index < ItemsView.Count ? ItemsView[index] : default;
            set
            {
                if (ItemsView is { } items) SelectedIndex = items.IndexOf(value);
                else
                {
                    Clear();
                    _wanted = (true, value);
                }
            }
        }

        private SelectedIndexes<T>? _selectedIndexes;
        private SelectedItems<T>? _selectedItems;

        public IReadOnlyList<int> SelectedIndexes => _selectedIndexes ??= new(this);
        public IReadOnlyList<T?> SelectedItems => ItemsView is null && _wanted.Is ? [_wanted.Item] : _selectedItems ??= new(this);

        object? ISelectionModel.SelectedItem { get => SelectedItem; set { if (value is T item) SelectedItem = item; else SelectedIndex = -1; } }
        IReadOnlyList<object?> ISelectionModel.SelectedItems => new SelectedItems<T>.Untyped(SelectedItems);
        event EventHandler<SelectionModelSelectionChangedEventArgs>? ISelectionModel.SelectionChanged { add => _selectionChanged += value; remove => _selectionChanged -= value; }

        public BatchUpdateOperation BatchUpdate() => new(this);
        protected void RaisePropertyChanged(string propertyName) => PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(propertyName));

        protected override void OnSourceCollectionChanged(NotifyCollectionChangedEventArgs e)
        {
            if (!_isOfControl) LeavingItems.Tell(e.OldItems, () => _model.ItemsChanged(FerroItemsChange.Of(e, ItemsView!.Count)));
        }

        private static IndexRange[] RangesOf(ReadOnlySpan<int> pairs)
        {
            var ranges = new IndexRange[pairs.Length / 2];
            for (int i = 0; i < ranges.Length; i++) ranges[i] = new IndexRange(pairs[i * 2], pairs[i * 2 + 1]);
            return ranges;
        }

        void IFerroModel.OnModelEvent(FerroModelEvent what, ReadOnlySpan<int> values)
        {
            _ranges = null;
            switch (what)
            {
                case FerroModelEvent.Property when values[0] < s_names.Length:
                    var name = s_names[values[0]];
                    if (name == nameof(SelectedIndexes)) _selectedIndexes?.RaiseCollectionReset();
                    else if (name == nameof(SelectedItems)) _selectedItems?.RaiseCollectionReset();
                    RaisePropertyChanged(name);
                    break;
                case FerroModelEvent.Indexes:
                    OnIndexesChanged(values[0], values[1]);
                    IndexesChanged?.Invoke(this, new SelectionModelIndexesChangedEventArgs(values[0], values[1]));
                    break;
                case FerroModelEvent.Lost: LostSelection?.Invoke(this, EventArgs.Empty); break;
                case FerroModelEvent.Reset:
                    OnSourceReset();
                    SourceReset?.Invoke(this, EventArgs.Empty);
                    break;
                case FerroModelEvent.Selection: OnSelectionChanged(values[0], values[1], values[3..]); break;
            }
        }

        private void OnSelectionChanged(int joined, int left, ReadOnlySpan<int> values)
        {
            var (selected, deselected) = (RangesOf(values[..(joined * 2)]), RangesOf(values[(joined * 2)..((joined + left) * 2)]));
            // With other items, those that were selected are in the ones from before.
            var before = _former is { } former ? former.Value : ItemsView;
            // An index that is selected takes the place of the item that waits for its source.
            if (joined > 0 && ItemsView is null) _wanted = default;
            IReadOnlyList<T?>? gone = null;
            if (values.Length > (joined + left) * 2)
            {
                var items = new List<T?>();
                foreach (int index in values[((joined + left) * 2)..]) items.Add(LeavingItems.At(ItemsView, index) is T item ? item : default);
                gone = items;
            }
            var args = new SelectionModelSelectionChangedEventArgs<T>(SelectedIndexes<T>.Create(deselected), SelectedIndexes<T>.Create(selected), gone ?? SelectedItems<T>.Create(deselected, before), SelectedItems<T>.Create(selected, ItemsView));
            SelectionChanged?.Invoke(this, args);
            _selectionChanged?.Invoke(this, args);
        }
    }
}

namespace Avalonia.Controls.Primitives
{
    /// <summary>Between a selection model an application wrote itself and the one of FerroUI, which the control works with: each change of
    /// one is passed to the other.</summary>
    internal sealed class SelectionAdapter : IDisposable
    {
        private readonly ISelectionModel _theirs;
        private readonly SelectionModel<object?> _ours;
        private bool _isPassing;

        public SelectionAdapter(SelectingItemsControl control, ISelectionModel theirs)
        {
            (_theirs, _ours) = (theirs, new SelectionModel<object?>());
            ((IFerroSelection)_ours).GiveTo(control);
            _theirs.Source = control.ItemsView.Source;
            _ours.SingleSelect = _theirs.SingleSelect;
            PassOn();
            _theirs.SelectionChanged += OnTheirs;
            _theirs.IndexesChanged += OnTheirs;
            _theirs.SourceReset += OnTheirs;
            _theirs.PropertyChanged += OnTheirProperty;
            _ours.SelectionChanged += OnOurs;
            _ours.PropertyChanged += OnOurProperty;
        }

        public void Dispose()
        {
            _theirs.SelectionChanged -= OnTheirs;
            _theirs.IndexesChanged -= OnTheirs;
            _theirs.SourceReset -= OnTheirs;
            _theirs.PropertyChanged -= OnTheirProperty;
            _ours.SelectionChanged -= OnOurs;
            _ours.PropertyChanged -= OnOurProperty;
        }

        private void Pass(Action change)
        {
            if (_isPassing) return;
            _isPassing = true;
            try { change(); }
            finally { _isPassing = false; }
        }

        private void PassOn()
        {
            var ranges = new List<int>();
            foreach (int index in _theirs.SelectedIndexes)
                if (ranges.Count > 0 && ranges[^1] + 1 == index) ranges[^1] = index;
                else ranges.AddRange([index, index]);
            _ours.Select([.. ranges], _theirs.SelectedIndex, _theirs.AnchorIndex);
        }

        private void OnTheirs(object? sender, EventArgs e) => Pass(PassOn);

        private void OnTheirProperty(object? sender, PropertyChangedEventArgs e) => Pass(() =>
        {
            if (e.PropertyName is nameof(ISelectionModel.SingleSelect)) _ours.SingleSelect = _theirs.SingleSelect;
            else if (e.PropertyName is nameof(ISelectionModel.AnchorIndex)) _ours.AnchorIndex = _theirs.AnchorIndex;
        });

        private void OnOurs(object? sender, SelectionModelSelectionChangedEventArgs<object?> e) => Pass(() =>
        {
            _theirs.BeginBatchUpdate();
            foreach (int index in e.DeselectedIndexes) _theirs.Deselect(index);
            foreach (int index in e.SelectedIndexes) _theirs.Select(index);
            _theirs.AnchorIndex = _ours.AnchorIndex;
            _theirs.EndBatchUpdate();
        });

        private void OnOurProperty(object? sender, PropertyChangedEventArgs e) => Pass(() =>
        {
            if (e.PropertyName is nameof(ISelectionModel.SingleSelect)) _theirs.SingleSelect = _ours.SingleSelect;
            else if (e.PropertyName is nameof(ISelectionModel.AnchorIndex)) _theirs.AnchorIndex = _ours.AnchorIndex;
        });
    }

    /// <summary>FerroUI has the selection of the control. .NET has the item of an index, its value, and a list an application gives.</summary>
    [global::FerroUI.Avalonia.Interop.FerroHears("SelectedIndex", "SelectionMode")]
    public partial class SelectingItemsControl
    {
        private ISelectionModel? _selection;
        private SelectionAdapter? _adapter;
        private IList? _selectedItems;
        /// <summary>A value here follows another one: no change is an order.</summary>
        private bool _isFollowing;

        static SelectingItemsControl()
        {
            SelectedItemProperty.OverrideMetadata<SelectingItemsControl>(new DirectPropertyMetadata<object>(enableDataValidation: true));
            SelectedItemProperty.KeepManaged();
            SelectedValueProperty.KeepManaged();
        }

        protected ISelectionModel Selection
        {
            get => _selection ??= new SelectionModel<object?>(this);
            set
            {
                bool isGiven = value != null;
                // Without a model, as when a binding has lost its source, the control has an empty one of its own.
                value ??= new SelectionModel<object?> { SingleSelect = !SelectionMode.HasFlag(SelectionMode.Multiple) };
                var before = Selection;
                if (ReferenceEquals(before, value)) return;
                _adapter?.Dispose();
                _adapter = null;
                if (value is IFerroSelection own) own.GiveTo(this);
                else _adapter = new SelectionAdapter(this, value);
                _selection = value;
                RaisePropertyChanged(SelectionProperty, before, value);
                // A model of the application is all that says what is selected: there is no list beside it.
                var items = _selectedItems;
                HaveSelectedItems(null);
                _isModelGiven = isGiven;
                RaisePropertyChanged(SelectedItemsProperty, items!, null!);
                if (value.SelectedItem is { } item) Follow(() => SetCurrentValue(SelectedItemProperty, item));
            }
        }

        private bool _isModelGiven;

        private void Follow(Action change)
        {
            if (_isFollowing) return;
            _isFollowing = true;
            try { change(); }
            finally { _isFollowing = false; }
        }

        private int _toldIndex = -1;

        /// <summary>The index FerroUI has, also while it waits for the end of the initialization.</summary>
        public unsafe int SelectedIndex
        {
            get
            {
                if (FerroHandle == 0) return -1;
                FerroSharedRing.FlushIfPending();
                int index;
                FerroAbi.Check(FerroAbi.ferro_selecting_items_control_selected_index(FerroHandle, &index));
                return index;
            }
            set
            {
                TellItems();
                FerroElementBridge.Call(() => FerroAbi.ferro_selecting_items_control_set_selected_index(FerroHandle, value));
            }
        }

        internal override bool AdoptNumber(AvaloniaProperty property, int value)
        {
            if (property != SelectedIndexProperty) return false;
            var before = _toldIndex;
            _toldIndex = value;
            if (before != value) RaisePropertyChanged(SelectedIndexProperty, before, value);
            return true;
        }

        /// <summary>While the control is initialized FerroUI waits with the selection. Which of the properties says it, is its decision; which index an item
        /// has, is known here at the end.</summary>
        private int _updates;
        private (bool Is, object? Value) _wantedItem, _wantedValue;
        private bool _wantsItems;

        private protected override FerroHooks OverriddenMembers() => base.OverriddenMembers() | FerroHooks.DataContext;

        /// <summary>FerroUI waits with the selection while the data changes, too: the items and what is selected of them may come in any order.</summary>
        protected override void OnDataContextBeginUpdate()
        {
            base.OnDataContextBeginUpdate();
            _updates++;
        }

        protected override void OnDataContextEndUpdate()
        {
            base.OnDataContextEndUpdate();
            if (_updates == 0 || --_updates > 0) return;
            var (items, item, value) = TakeWanted();
            if (items) Follow(() => SelectItems(_selectedItems!, replace: true));
            else if (item.Is || value.Is) Follow(() => Select(item.Value, value.Value));
            else Follow(ShowSelectedItem);
        }

        private (bool Items, (bool Is, object? Value) Item, (bool Is, object? Value) Value) TakeWanted()
        {
            var wanted = (_wantsItems, _wantedItem, _wantedValue);
            (_wantsItems, _wantedItem, _wantedValue) = (false, default, default);
            return wanted;
        }

        public override void BeginInit()
        {
            base.BeginInit();
            BeginUpdate();
        }

        /// <summary>The bindings to another data context change one after another: what is selected is decided when all have.</summary>
        protected override void OnDataContextBeginUpdate()
        {
            base.OnDataContextBeginUpdate();
            BeginUpdate();
        }

        protected override void OnDataContextEndUpdate()
        {
            base.OnDataContextEndUpdate();
            EndUpdate();
        }

        protected override void OnInitialized()
        {
            base.OnInitialized();
            if (ItemsSource is null && ItemsView.Count > 0 && FerroHandle != 0 && FerroNative.IsAvailable) FerroElementBridge.Call(() => FerroImports.SelectMarked(FerroHandle));
        }

        private void BeginUpdate()
        {
            if (_updates++ == 0) FerroElementBridge.Call(() => FerroImports.SelectingUpdate(EnsureElement(), true));
        }

        public override void EndInit()
        {
            EndUpdate();
            base.EndInit();
        }

        private void EndUpdate()
        {
            if (_updates > 0 && --_updates == 0)
            {
                var (items, item, value) = TakeWanted();
                if (value.Is && IndexOfValue(value.Value) is >= 0 and var found) FerroImports.SelectItem(FerroHandle, found);
                else if (item.Is) FerroImports.SelectItem(FerroHandle, ItemsView.IndexOf(item.Value));
                FerroElementBridge.Call(() => FerroImports.SelectingUpdate(FerroHandle, false));
                if (items) Follow(() => SelectItems(_selectedItems!, replace: true));
                // Without items what is wanted waits for them.
                if (HasItems || !(item.Is || value.Is)) Follow(ShowSelectedItem);
            }
        }

        internal override void ElementSelectionChanged(ReadOnlySpan<int> indexes, int added, int removed)
        {
            var (selected, deselected) = (new object?[added], new object?[removed]);
            for (int i = 0; i < added; i++) selected[i] = LeavingItems.At(ItemsView, indexes[i]);
            for (int i = 0; i < removed; i++) deselected[i] = LeavingItems.At(ItemsView, indexes[added + i]);
            Remember(indexes[..added], selected, removed > 0);
            Follow(() =>
            {
                ShowSelectedItem();
                if (_selectedItems is not { IsReadOnly: false, IsFixedSize: false } list) return;
                foreach (var item in deselected) list.Remove(item);
                foreach (var item in selected) list.Add(item);
            });
            RaiseEvent(new SelectionChangedEventArgs(SelectionChangedEvent, deselected, selected) { Source = this });
        }

        /// <summary>The selected items by their indexes, for the time after a reset, when nothing else has them.</summary>
        private readonly List<object?> _remembered = new();
        private int _last = -1;

        private void Remember(ReadOnlySpan<int> indexes, object?[] selected, bool isLess)
        {
            bool isBehind = !isLess && (indexes.Length == 0 || indexes[0] > _last);
            for (int i = 1; isBehind && i < indexes.Length; i++) isBehind = indexes[i] > indexes[i - 1];
            if (isBehind) _remembered.AddRange(selected);
            else
            {
                _remembered.Clear();
                _remembered.AddRange(Selection.SelectedItems);
            }
            _last = _remembered.Count == 0 ? -1 : isBehind ? indexes.Length > 0 ? indexes[^1] : _last : Selection.SelectedIndexes[^1];
        }

        private protected override unsafe void TellChange(IList? leaving, bool isAll, Action tell)
        {
            // Their indexes are others now.
            if (_remembered.Count > 0) _last = int.MaxValue;
            if (!isAll || _remembered.Count == 0)
            {
                base.TellChange(leaving, isAll, tell);
                return;
            }
            var before = _remembered.ToArray();
            var places = Array.ConvertAll(before, ItemsView.IndexOf);
            fixed (int* first = places) FerroImports.ItemsKeep(first, places.Length);
            base.TellChange(before, isAll, tell);
        }

        private void ShowSelectedItem()
        {
            var item = LeavingItems.At(ItemsView, SelectedIndex is >= 0 and var index ? index : int.MaxValue);
            SetCurrentValue(SelectedItemProperty, item!);
            SetCurrentValue(SelectedValueProperty, ValueOf(item)!);
        }

        private protected override void ResetItems(ulong handle)
        {
            base.ResetItems(handle);
            // What was wanted before there were items.
            if (_updates == 0 && HasItems && SelectedIndex < 0 && (SelectedItem ?? SelectedValue) != null) Follow(() => Select(SelectedItem, SelectedValue));
            // An index that waited for the items has one now.
            else if (_updates == 0 && HasItems && SelectedIndex >= 0) Follow(ShowSelectedItem);
        }

        private void Select(object? item, object? value)
        {
            SelectedIndex = item != null ? ItemsView.IndexOf(item) : IndexOfValue(value);
            ShowSelectedItem();
        }

        private int IndexOfValue(object? value)
        {
            for (int i = 0; value != null && i < ItemsView.Count; i++) if (Equals(ValueOf(ItemsView[i]), value)) return i;
            return -1;
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (_updates > 0)
            {
                if (_isFollowing) return;
                if (change.Property == SelectedItemProperty) _wantedItem = (true, change.NewValue);
                else if (change.Property == SelectedValueProperty) _wantedValue = (true, change.NewValue);
                return;
            }
            if (change.Property == SelectedIndexProperty) Follow(ShowSelectedItem);
            else if (change.Property == SelectedItemProperty && HasItems) Follow(() => Select(change.NewValue, null));
            else if (change.Property == SelectedValueProperty && HasItems) Follow(() => Select(null, change.NewValue));
            else if (change.Property == SelectedValueBindingProperty) Follow(ShowSelectedItem);
        }

        /// <summary>The value of an item, as the binding for it says.</summary>
        private object? ValueOf(object? item)
        {
            if (item is null || SelectedValueBinding is not { } binding) return item;
            _value ??= new();
            _value.UpdateBinding(binding);
            return _value.Evaluate(item);
        }

        private Utils.BindingEvaluator<object?>? _value;

        /// <summary>The selected items, as a list that can be changed too.</summary>
        protected IList? SelectedItems
        {
            get
            {
                if (_selectedItems is null && !_isModelGiven) HaveSelectedItems(new AvaloniaList<object?>(Selection.SelectedItems));
                return _selectedItems;
            }
            set
            {
                var before = _selectedItems;
                if (before != null && ReferenceEquals(before, value)) return;
                HaveSelectedItems(value ?? new AvaloniaList<object?>());
                if (_updates > 0) _wantsItems = true;
                else Follow(() => SelectItems(_selectedItems!, replace: true));
                RaisePropertyChanged(SelectedItemsProperty, before!, _selectedItems!);
            }
        }

        private void HaveSelectedItems(IList? list)
        {
            if (_selectedItems is INotifyCollectionChanged before) before.CollectionChanged -= OnSelectedItemsChanged;
            _selectedItems = list;
            if (list is INotifyCollectionChanged now) now.CollectionChanged += OnSelectedItemsChanged;
        }

        private void OnSelectedItemsChanged(object? sender, NotifyCollectionChangedEventArgs e) => Follow(() =>
        {
            if (e.Action == NotifyCollectionChangedAction.Reset) SelectItems((IList)sender!, replace: true);
            else if (e.Action != NotifyCollectionChangedAction.Move) SelectItems(e.NewItems ?? Array.Empty<object?>(), replace: false, e.OldItems);
        });

        private void SelectItems(IList items, bool replace, IList? others = null)
        {
            using (Selection.BatchUpdate())
            {
                if (replace) Selection.Clear();
                foreach (var item in others ?? Array.Empty<object?>()) if (ItemsView.IndexOf(item) is >= 0 and var index) Selection.Deselect(index);
                foreach (var item in items) if (ItemsView.IndexOf(item) is >= 0 and var index) Selection.Select(index);
            }
            ShowSelectedItem();
        }
    }
}
