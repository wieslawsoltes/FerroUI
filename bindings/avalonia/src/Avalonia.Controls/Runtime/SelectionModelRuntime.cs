#nullable enable
using System.Runtime.InteropServices;
using Avalonia.Controls.Selection;

namespace Avalonia.Controls
{
    public partial class ListBox
    {
        /// <summary>The scroll viewer in the template, also in one of FerroUI.</summary>
        public IScrollable? Scroll => Template is null ? this.FindDescendantOfType<ScrollViewer>() : _scroll;
    }
}

namespace Avalonia.Controls.Selection
{
    /// <summary>What is read of a selection, and done to it, as <c>managed_selection</c> numbers it.</summary>
    internal enum FerroSelect
    {
        Index, Anchor, Count, IsSingle, IsSelected, SelectedAt,
        SetIndex, SetAnchor, SetSingle, Begin, End, Select, Deselect, SelectRange, DeselectRange, SelectAll, Clear,
        TakeSource, Hold, Watch, BeginUpdate, EndUpdate, SelectFirst, Give,
    }

    /// <summary>What happens to it; a property is told by its number in <see cref="ControlSelection.Properties"/>.</summary>
    internal enum FerroSelected { Changed, Reset, Lost, Indexes, Property = 8 }

    /// <summary>The model of a control: FerroUI has what is selected, by the places of the items, and changes it. This reads it there, and knows the items.</summary>
    internal abstract class ControlSelection(SelectingItemsControl control) : ISelectionModel
    {
        /// <summary>The names of what a model tells to be others, by their numbers in FerroUI.</summary>
        internal static readonly PropertyChangedEventArgs[] Properties = Array.ConvertAll(
            new[] { nameof(SelectedIndex), nameof(SelectedItem), nameof(AnchorIndex), nameof(SelectedIndexes), nameof(SelectedItems), nameof(SingleSelect), nameof(Source) },
            static name => new PropertyChangedEventArgs(name));

        private readonly Ranges _ranges = new(control);
        private SelectedIndexes<object?>? _selectedIndexes;
        private SelectedItems<object?>? _selectedItems;
        /// <summary>What is to be selected as soon as there are items.</summary>
        private IList? _initSelectedItems;
        private bool _isHeld;
        private EventHandler<SelectionModelIndexesChangedEventArgs>? _indexesChanged;
        private PropertyChangedEventHandler? _propertyChanged;

        public IEnumerable? Source { get => ItemsView?.Source; set => SetSource(value); }
        protected ItemsSourceView<object?>? ItemsView { get; private set; }
        public bool SingleSelect { get => control.Ask(FerroSelect.IsSingle) != 0; set => Do(FerroSelect.SetSingle, value ? 1 : 0); }
        public int SelectedIndex { get => control.Ask(FerroSelect.Index); set => Do(FerroSelect.SetIndex, value); }
        public int AnchorIndex { get => control.Ask(FerroSelect.Anchor); set => Do(FerroSelect.SetAnchor, value); }
        public int Count => control.Ask(FerroSelect.Count);
        public bool IsSelected(int index) => control.Ask(FerroSelect.IsSelected, index) != 0;

        public object? SelectedItem
        {
            get => ItemsView is { } items ? SelectedIndex is >= 0 and var index && index < items.Count ? items[index] : null : _initSelectedItems?[0];
            set
            {
                if (value is null || ItemsView != null) SelectedIndex = value is null ? -1 : ItemsView!.IndexOf(value);
                else
                {
                    Clear();
                    SetInitSelectedItems(new[] { value });
                }
            }
        }

        public IReadOnlyList<int> SelectedIndexes => _selectedIndexes ??= new(_ranges);
        public IReadOnlyList<object?> SelectedItems => ItemsView is null && _initSelectedItems is { } wanted ? [.. wanted.Cast<object?>()] : _selectedItems ??= new(_ranges, ItemsView);

        public event EventHandler<SelectionModelSelectionChangedEventArgs>? SelectionChanged;
        public event EventHandler? LostSelection;
        public event EventHandler? SourceReset;

        // FerroUI tells these only where somebody hears them.
        public event EventHandler<SelectionModelIndexesChangedEventArgs>? IndexesChanged { add => Watch(_indexesChanged += value); remove => Watch(_indexesChanged -= value); }
        public event PropertyChangedEventHandler? PropertyChanged { add => Watch(_propertyChanged += value); remove => Watch(_propertyChanged -= value); }
        private void Watch(Delegate? _) => Do(FerroSelect.Watch, _indexesChanged is null && _propertyChanged is null ? 0 : 1);

        public SelectionModelExtensions.BatchUpdateOperation BatchUpdate() => new(this);
        public void BeginBatchUpdate() => Do(FerroSelect.Begin);
        public void EndBatchUpdate() => Do(FerroSelect.End);
        public void Select(int index) => Do(FerroSelect.Select, index);
        public void Deselect(int index) => Do(FerroSelect.Deselect, index);
        public void SelectRange(int start, int end) => Do(FerroSelect.SelectRange, start, end);
        public void DeselectRange(int start, int end) => Do(FerroSelect.DeselectRange, start, end);
        public void SelectAll() => Do(FerroSelect.SelectAll);
        public void Clear() => Do(FerroSelect.Clear);

        private void Do(FerroSelect what, int first = 0, int last = 0)
        {
            if (what is FerroSelect.SetIndex or >= FerroSelect.Select and <= FerroSelect.Clear) _initSelectedItems = null;
            control.Do(what, first, last);
        }

        private protected void SetInitSelectedItems(IList items) => _initSelectedItems = items.Count > 0 ? items : null;

        /// <summary>Has FerroUI select among other items. Those from before are known until it says that it does.</summary>
        private protected virtual void SetSource(IEnumerable? value)
        {
            if (Source == value) return;
            if (_initSelectedItems is { } wanted && value is IList items)
            {
                FerroImports.SelectionWants([.. wanted.Cast<object?>().Select(items.IndexOf)]);
                _initSelectedItems = null;
            }
            control.TellSource();
            Do(FerroSelect.TakeSource);
            Show(value);
        }

        internal void Show(IEnumerable? source)
        {
            if (Source == source) return;
            ItemsView = source is null ? null : ItemsSourceView.GetOrCreate<object?>(source);
            _selectedItems = null;
        }

        protected void OnSourceCollectionChangeStarted()
        {
            _isHeld = true;
            Do(FerroSelect.Hold, 1);
        }

        protected virtual void OnSourceCollectionChangeFinished()
        {
            if (_isHeld) Do(FerroSelect.Hold, 0);
            _isHeld = false;
        }

        protected virtual void OnSourceCollectionChanged(NotifyCollectionChangedEventArgs e) { }

        protected void RaisePropertyChanged(string name) => RaisePropertyChanged(new PropertyChangedEventArgs(name));

        internal void RaisePropertyChanged(PropertyChangedEventArgs e)
        {
            if (e == Properties[^1]) Show(control.ItemsView.TryGetInitializedSource());
            control.OnSelectionModelPropertyChanged(this, e);
            _propertyChanged?.Invoke(this, e);
        }

        internal void RaiseIndexesChanged(int start, int delta) => _indexesChanged?.Invoke(this, new(start, delta));
        internal void RaiseLostSelection() => LostSelection?.Invoke(this, EventArgs.Empty);
        private protected void RaiseSourceReset() => SourceReset?.Invoke(this, EventArgs.Empty);
        internal void RaiseSelectionChanged(SelectionModelSelectionChangedEventArgs? e) { if (e != null) SelectionChanged?.Invoke(this, e); }
        private protected bool IsHeard => SelectionChanged != null;

        private protected void ResetViews()
        {
            _selectedIndexes?.RaiseCollectionReset();
            _selectedItems?.RaiseCollectionReset();
        }

        /// <summary>A change as an event has it. The items that left the source with it are named by their places among those.</summary>
        private protected SelectionModelSelectionChangedEventArgs<object?> Describe(ReadOnlySpan<IndexRange> joined, ReadOnlySpan<IndexRange> left, FerroChange flags)
        {
            var (selected, deselected) = (joined.ToArray(), left.ToArray());
            if ((flags & FerroChange.Leaving) == 0)
                return new(new SelectedIndexes<object?>(deselected), new SelectedIndexes<object?>(selected), new SelectedItems<object?>(deselected, (flags & FerroChange.Unknown) != 0 ? null : ItemsView), new SelectedItems<object?>(selected, ItemsView));
            return new(null, new SelectedIndexes<object?>(selected), [.. IndexRange.EnumerateIndices(deselected).Select(place => control.ItemAt(-1 - place))], new SelectedItems<object?>(selected, ItemsView));
        }

        /// <summary>The ranges that are selected, where FerroUI has them: a change puts others there.</summary>
        private sealed class Ranges(SelectingItemsControl control) : IReadOnlyList<IndexRange>
        {
            public int Count => control.SelectedRanges.Length;
            public IndexRange this[int index] => control.SelectedRanges[index];
            public IEnumerator<IndexRange> GetEnumerator() { for (int i = 0; i < Count; i++) yield return this[i]; }
            IEnumerator IEnumerable.GetEnumerator() => GetEnumerator();
        }
    }

    /// <summary>What is said with a change (<c>managed_selection</c>).</summary>
    [Flags]
    internal enum FerroChange { None, Leaving = 1, Unknown = 2, WithProperties = 4 }

    /// <summary>The list of the selected items, which an application can change too. It is there from when somebody asks for it, or when more than one item is selected: the control has a single one.</summary>
    internal partial class InternalSelectionModel
    {
        /// <summary>FerroUI has selected others: what an event has of it, where somebody wants it.</summary>
        internal SelectionModelSelectionChangedEventArgs<object?>? Follow(ReadOnlySpan<IndexRange> joined, ReadOnlySpan<IndexRange> left, FerroChange flags, bool isWanted)
        {
            ResetViews();
            bool isListed = _writableSelectedItems != null && _ignoreModelChanges == 0;
            if (_writableSelectedItems is null && Count > 1) _ = WritableSelectedItems;
            var change = isListed || isWanted || IsHeard ? Describe(joined, left, flags) : null;
            if (isListed) OnSelectionChanged(this, change!);
            return change;
        }

        /// <summary>All items are others: those that are still there are selected again. The ones that were, for who is told that they are gone.</summary>
        internal object?[] Restore(object? single)
        {
            if (_writableSelectedItems is null && single != null)
            {
                _writableSelectedItems = new AvaloniaList<object?> { single };
                SubscribeToSelectedItems();
            }
            object?[] before = [.. _writableSelectedItems?.Cast<object?>() ?? []];
            SyncFromSelectedItems();
            RaiseSourceReset();
            return before;
        }

        /// <summary>The items change while <see cref="EndChange"/> is awaited.</summary>
        internal void BeginChange(NotifyCollectionChangedEventArgs e) => OnSourceCollectionChanged(e);
        internal void EndChange() => OnSourceCollectionChangeFinished();
    }
}

namespace Avalonia.Controls.Primitives
{
    /// <summary>FerroUI has the selection of the control, but for a model an application gives, which it asks. .NET has the items, the value of the selected one, and
    /// what waits for the end of an update.</summary>
    [global::FerroUI.Avalonia.Interop.FerroHears("SelectedValue", "SelectedValueBinding")]
    public unsafe partial class SelectingItemsControl
    {
        /// <summary>The old value of a property that is told to be another one.</summary>
        private struct Held<T>
        {
            public T Target;
            public readonly void TryGetTarget(out T target) => target = Target;
            public void SetTarget(T target) => Target = target;
        }

        private Held<object?> _oldSelectedItem;
        private Held<IList?> _oldSelectedItems;
        /// <summary>What the model of an application has selected.</summary>
        private IList<object?> _selectedItemsSnapshot = Array.Empty<object?>();
        private bool _isGiven, _isReplaced;

        static SelectingItemsControl()
        {
            SelectedItemProperty.OverrideMetadata<SelectingItemsControl>(new DirectPropertyMetadata<object>(enableDataValidation: true));
            foreach (var property in new AvaloniaProperty[] { SelectedIndexProperty, SelectedItemProperty, SelectedValueProperty }) property.KeepManaged();
        }

        private protected override FerroHooks OverriddenMembers() => base.OverriddenMembers() | FerroHooks.DataContext | FerroHooks.Trees;

        /// <summary>Reads something of the selection of FerroUI.</summary>
        internal int Ask(FerroSelect what, int index = 0)
        {
            FerroSharedRing.FlushIfPending();
            return FerroImports.SelectionOf((void*)Address, (int)what, index);
        }

        /// <summary>The ranges it has, until it changes.</summary>
        internal ReadOnlySpan<IndexRange> SelectedRanges
        {
            get
            {
                FerroSharedRing.FlushIfPending();
                int count;
                var first = FerroImports.SelectionRanges((void*)Address, &count);
                return new(first, count);
            }
        }

        /// <summary>Has FerroUI change it, which knows of the items first.</summary>
        internal void Do(FerroSelect what, int first = 0, int last = 0)
        {
            if (what < FerroSelect.TakeSource) TellItems();
            FerroElementBridge.Enter();
            try { FerroNative.Check(FerroImports.SelectionDo(FerroHandle, (int)what, first, last)); }
            finally { FerroElementBridge.Leave(); }
        }

        private protected override void OnItemsViewSourceChanged()
        {
            if (_isGiven) TellSource();
            if (_updateState is null) TryInitializeSelectionSource(_selection, true);
            base.OnItemsViewSourceChanged();
        }

        private protected override void TellChange(NotifyCollectionChangedEventArgs e)
        {
            var own = _selection as InternalSelectionModel;
            own?.BeginChange(e);
            try { base.TellChange(e); }
            finally { own?.EndChange(); }
        }

        private void InitializeSelectionModel(ISelectionModel model)
        {
            bool isGiven = model is not InternalSelectionModel;
            if (!isGiven && _isReplaced) Do(FerroSelect.Give);
            if (_updateState is null) TryInitializeSelectionSource(model, false);
            (_oldSelectedIndex, _oldSelectedItem.Target, _isGiven) = (model.SelectedIndex, model.SelectedItem, isGiven);
            if (isGiven)
            {
                _selectedItemsSnapshot = [.. model.SelectedItems];
                _items.PreCollectionChanged += OnItemsViewPreCollectionChanged;
                model.PropertyChanged += OnGivenPropertyChanged;
                model.SelectionChanged += OnSelectionModelSelectionChanged;
                model.LostSelection += OnSelectionModelLostSelection;
                Do(FerroSelect.Give, 1);
            }
            if (model.SelectedIndex != -1) RaiseSelectionChanged([], [.. Selection.SelectedItems]);
        }

        private void DeinitializeSelectionModel(ISelectionModel? model)
        {
            _isReplaced = model != null;
            if (!_isGiven) return;
            _items.PreCollectionChanged -= OnItemsViewPreCollectionChanged;
            model!.PropertyChanged -= OnGivenPropertyChanged;
            model.SelectionChanged -= OnSelectionModelSelectionChanged;
            model.LostSelection -= OnSelectionModelLostSelection;
        }

        /// <summary>Tells FerroUI what happened to the model of an application: the indexes that joined, and behind them those that left.</summary>
        private void TellGiven(FerroSelected what, int[] indexes, int joined)
        {
            TellItems();
            FerroElementBridge.Enter();
            try { fixed (int* first = indexes) FerroNative.Check(FerroImports.SelectionEvent(FerroHandle, (int)what, first, joined, indexes.Length - joined)); }
            finally { FerroElementBridge.Leave(); }
        }

        private void OnGivenPropertyChanged(object? sender, PropertyChangedEventArgs e)
        {
            if (Array.FindIndex(ControlSelection.Properties, known => known.PropertyName == e.PropertyName) is >= 0 and var number) TellGiven(FerroSelected.Property + number, [], 0);
            OnSelectionModelPropertyChanged(sender, e);
        }

        internal override void ElementSelectionChanged(int what, ReadOnlySpan<int> joined, int joinedRanges, ReadOnlySpan<int> left, int leftRanges, int flags)
        {
            if (_selection is null) ((InternalSelectionModel)(_selection = CreateDefaultSelectionModel())).Show(_items.TryGetInitializedSource());
            if (_selection is not InternalSelectionModel own) return;
            switch ((FerroSelected)what)
            {
                case FerroSelected.Changed:
                    if (((FerroChange)flags & FerroChange.WithProperties) != 0)
                    {
                        OnSelectionModelPropertyChanged(own, ControlSelection.Properties[0]);
                        OnSelectionModelPropertyChanged(own, ControlSelection.Properties[1]);
                    }
                    // What came and went is described for those who want it.
                    bool isHeard = SelectionChangedEvent.ReachesAnybody;
                    var change = own.Follow(MemoryMarshal.Cast<int, IndexRange>(joined), MemoryMarshal.Cast<int, IndexRange>(left), (FerroChange)flags, isHeard);
                    UpdateSelectedValueFromItem();
                    _selectedItemsBeforeReset = null;
                    if (isHeard) RaiseSelectionChanged(change!.DeselectedItems, change.SelectedItems);
                    own.RaiseSelectionChanged(change);
                    break;
                case FerroSelected.Reset: _selectedItemsBeforeReset = own.Restore(_oldSelectedItem.Target); break;
                case FerroSelected.Lost:
                    OnSelectionModelLostSelection(own, EventArgs.Empty);
                    own.RaiseLostSelection();
                    break;
                case FerroSelected.Indexes: own.RaiseIndexesChanged(joined[0], joined[1]); break;
                default: own.RaisePropertyChanged(ControlSelection.Properties[what - (int)FerroSelected.Property]); break;
            }
        }

        /// <summary>FerroUI asks the model of an application, or changes it.</summary>
        internal override int ElementSelectionCall(int what, int first, int last)
        {
            var model = _selection!;
            switch ((FerroSelect)what)
            {
                case FerroSelect.Index: return model.SelectedIndex;
                case FerroSelect.Anchor: return model.AnchorIndex;
                case FerroSelect.Count: return model.Count;
                case FerroSelect.IsSingle: return model.SingleSelect ? 1 : 0;
                case FerroSelect.IsSelected: return model.IsSelected(first) ? 1 : 0;
                case FerroSelect.SelectedAt: return model.SelectedIndexes[first];
                case FerroSelect.SetIndex: model.SelectedIndex = first; break;
                case FerroSelect.SetAnchor: model.AnchorIndex = first; break;
                case FerroSelect.SetSingle: model.SingleSelect = first != 0; break;
                case FerroSelect.Begin: model.BeginBatchUpdate(); break;
                case FerroSelect.End: model.EndBatchUpdate(); break;
                case FerroSelect.Select: model.Select(first); break;
                case FerroSelect.Deselect: model.Deselect(first); break;
                case FerroSelect.SelectRange: model.SelectRange(first, last); break;
                case FerroSelect.DeselectRange: model.DeselectRange(first, last); break;
                case FerroSelect.SelectAll: model.SelectAll(); break;
                case FerroSelect.Clear: model.Clear(); break;
            }
            return 0;
        }
    }
}
