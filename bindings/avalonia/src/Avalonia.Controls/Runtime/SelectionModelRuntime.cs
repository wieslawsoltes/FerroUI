#nullable enable
using System.Runtime.InteropServices;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Selection;
using Avalonia.Controls.Utils;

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
    /// <summary>What FerroUI tells and asks the one who has a selection.</summary>
    internal interface ISelectionOwner
    {
        /// <summary>The object of FerroUI with the selection.</summary>
        AvaloniaObject At { get; }
        void Told(FerroSelected what, ReadOnlySpan<IndexRange> joined, ReadOnlySpan<IndexRange> left, FerroChange flags);
        int Asked(FerroSelect what, int first, int last);
    }

    /// <summary>The object of FerroUI with the selection of a model that belongs to no control.</summary>
    internal sealed class SelectionPeer(ISelectionOwner owner) : AvaloniaObject
    {
        protected override ulong CreateNativeFerroHandle()
        {
            FerroNative.EnsureUiInitialized();
            return FerroImports.SelectionNew();
        }

        private protected override void OnNativeObjectCreated(ulong handle) => FerroElementBridge.Attach(handle, Weak, 0);

        internal override void ElementSelectionChanged(int what, ReadOnlySpan<int> joined, int joinedRanges, ReadOnlySpan<int> left, int leftRanges, int flags)
            => owner.Told((FerroSelected)what, MemoryMarshal.Cast<int, IndexRange>(joined), MemoryMarshal.Cast<int, IndexRange>(left), (FerroChange)flags);

        internal override int ElementSelectionCall(int what, int first, int last) => owner.Asked((FerroSelect)what, first, last);
    }

    /// <summary>The selection an object of FerroUI has, a control or one of its own.</summary>
    internal static class FerroSelection
    {
        /// <summary>What a model tells to be another one, by its number in FerroUI.</summary>
        internal static readonly PropertyChangedEventArgs[] Properties = Array.ConvertAll(
            new[] { nameof(ISelectionModel.SelectedIndex), nameof(ISelectionModel.SelectedItem), nameof(ISelectionModel.AnchorIndex), nameof(ISelectionModel.SelectedIndexes), nameof(ISelectionModel.SelectedItems), nameof(ISelectionModel.SingleSelect), nameof(ISelectionModel.Source) },
            static name => new PropertyChangedEventArgs(name));
    }

    /// <summary>The indexes in ranges, or what is at them: in those a selection has now, or in those of a change.</summary>
    internal sealed unsafe class SelectionList<T>(Func<int, T?> item, AvaloniaObject? selection, IndexRange[]? ranges = null) : ReadOnlySelectionListBase<T>
    {
        /// <summary>The ranges of a change, or those that are selected, which lie in FerroUI until others are.</summary>
        private ReadOnlySpan<IndexRange> Ranges
        {
            get
            {
                if (ranges != null) return ranges;
                FerroChanges.TakeIfPending();
                int count;
                var first = FerroImports.SelectionRanges((void*)selection!.NativeAddress, &count);
                return new(first, count);
            }
        }

        public override int Count
        {
            get
            {
                int count = 0;
                foreach (ref readonly var range in Ranges) count += range.End - range.Begin + 1;
                return count;
            }
        }

        public override T? this[int index]
        {
            get
            {
                int place = index;
                foreach (ref readonly var range in Ranges)
                {
                    if (place >= 0 && place <= range.End - range.Begin) return item(range.Begin + place);
                    place -= range.End - range.Begin + 1;
                }
                throw new IndexOutOfRangeException("The index was out of range.");
            }
        }

        public override IEnumerator<T?> GetEnumerator()
        {
            foreach (var range in Ranges.ToArray())
                for (int index = range.Begin; index <= range.End; index++) yield return item(index);
        }
    }

    /// <summary>FerroUI has the ranges, and does to them what a change of the items does. .NET has the items, and the members a class of an application overrides,
    /// which FerroUI asks for.</summary>
    public abstract unsafe partial class SelectionNodeBase<T> : ISelectionOwner, ICollectionChangedListener
    {
        private static readonly System.Collections.Concurrent.ConcurrentDictionary<Type, int> s_overridden = new();
        private IEnumerable? _source;
        /// <summary>The items it gets with the call that runs.</summary>
        private (IEnumerable? Source, ItemsSourceView<T>? Items) _next;
        private NotifyCollectionChangedEventArgs? _change;
        /// <summary>From where the indexes move, as the class of an application says.</summary>
        private int _shiftIndex;

        protected SelectionNodeBase()
        {
            At = new SelectionPeer(this);
            int members = s_overridden.GetOrAdd(GetType(), _ => (IsOverridden(OnSourceReset) ? 1 : 0) | (IsOverridden(OnSelectionRemoved) ? 2 : 0) | (IsOverridden(OnItemsAdded) ? 4 : 0) | (IsOverridden(OnIndexesChanged) ? 8 : 0));
            HearsIndexes = members > 7;
            if ((members & 7) != 0) Do(FerroSelect.Overrides, members & 7);
            if (HearsIndexes) Do(FerroSelect.Watch, 1);
        }

        private protected SelectionNodeBase(AvaloniaObject at) => At = at;
        private static bool IsOverridden(Delegate member) => !OwnAssemblies.Contains(member.Method.DeclaringType!);

        AvaloniaObject ISelectionOwner.At => At;
        private protected AvaloniaObject At { get; }
        /// <summary>Whether the class of an application hears the indexes that are others.</summary>
        private protected bool HearsIndexes { get; }
        /// <summary>The change of the items that is under way: FerroUI names those that leave by their places in it.</summary>
        private protected virtual NotifyCollectionChangedEventArgs? Change => _change;

        private protected int Ask(FerroSelect what, int first = 0, int last = 0) => FerroElementBridge.AskSelection((void*)At.NativeAddress, (int)what, first, last);
        private protected virtual void Do(FerroSelect what, int first = 0, int last = 0)
        {
            if (At is SelectingItemsControl control) control.Do(what, first, last);
            else FerroCalls.SelectionDo(At.FerroHandle, (int)what, first, last, (_next.Items ?? ItemsView)?.Count ?? 0);
        }

        protected IEnumerable? Source
        {
            get => _source;
            set
            {
                if (_source == value) return;
                _next = (value, value is null ? null : ItemsSourceView.GetOrCreate<T>(value));
                try
                {
                    OnSourceChanging(_next.Items);
                    PassSource();
                }
                finally { _next = default; }
            }
        }

        private protected virtual void OnSourceChanging(ItemsSourceView<T>? items) { }

        /// <summary>Has FerroUI select among other items. Those from before are known until it says that it does.</summary>
        private protected virtual void PassSource() => Do(FerroSelect.SetSource, _next.Source is null ? 0 : 1);

        private protected void Show(IEnumerable? source, ItemsSourceView<T>? items)
        {
            if (At is SelectionPeer)
            {
                if (ItemsView?.Source is INotifyCollectionChanged before) CollectionChangedEventManager.Instance.RemoveListener(before, this);
                if (items?.Source is INotifyCollectionChanged now) CollectionChangedEventManager.Instance.AddListener(now, this);
            }
            (_source, ItemsView) = (source, items);
        }

        void ICollectionChangedListener.PreChanged(INotifyCollectionChanged sender, NotifyCollectionChangedEventArgs e) => OnSourceCollectionChangeStarted();
        void ICollectionChangedListener.Changed(INotifyCollectionChanged sender, NotifyCollectionChangedEventArgs e) => OnSourceCollectionChanged(e);
        void ICollectionChangedListener.PostChanged(INotifyCollectionChanged sender, NotifyCollectionChangedEventArgs e) => OnSourceCollectionChangeFinished();

        protected virtual void OnSourceCollectionChanged(NotifyCollectionChangedEventArgs e)
        {
            var before = _change;
            var change = new SelectionItems { Action = (int)e.Action, NewIndex = e.NewStartingIndex, NewCount = e.NewItems?.Count ?? 0, OldIndex = e.OldStartingIndex, OldCount = e.OldItems?.Count ?? 0, Count = ItemsView?.Count ?? 0 };
            _change = e;
            try { FerroCalls.SelectionItems(At.FerroHandle, &change); }
            finally { _change = before; }
        }

        protected virtual CollectionChangeState OnItemsAdded(int index, IList items) => new() { ShiftIndex = index, ShiftDelta = Ask(FerroSelect.OnItemsAdded, index, items.Count) };

        int ISelectionOwner.Asked(FerroSelect what, int first, int last)
        {
            if (what != FerroSelect.OnItemsAdded) return _shiftIndex;
            var state = OnItemsAdded(first, Change!.NewItems!);
            _shiftIndex = state.ShiftIndex;
            return state.ShiftDelta;
        }

        void ISelectionOwner.Told(FerroSelected what, ReadOnlySpan<IndexRange> joined, ReadOnlySpan<IndexRange> left, FerroChange flags) => Told(what, joined, left, flags);

        internal virtual void Told(FerroSelected what, ReadOnlySpan<IndexRange> joined, ReadOnlySpan<IndexRange> left, FerroChange flags)
        {
            switch (what)
            {
                case FerroSelected.Source when At is SelectionPeer: Show(_next.Source, _next.Items); break;
                case FerroSelected.Indexes: OnIndexesChanged(joined[0].Begin, joined[0].End); break;
                case FerroSelected.SourceReset: OnSourceReset(); break;
                case FerroSelected.Removed: OnSelectionRemoved(joined[0].Begin, joined[0].End, Leaving(left)); break;
            }
        }

        /// <summary>The items that leave with the change, by their places in it.</summary>
        private protected List<T> Leaving(ReadOnlySpan<IndexRange> places)
        {
            var (items, leaving) = (new List<T>(), Change?.OldItems);
            foreach (ref readonly var range in places)
                for (int place = range.Begin; place <= range.End; place++) items.Add(place < leaving?.Count ? (T)leaving[place]! : default!);
            return items;
        }
    }

    /// <summary>A model of an application: FerroUI has what is selected, by the places of the items, and changes it with one call. .NET knows the items, and tells its
    /// events.</summary>
    public unsafe partial class SelectionModel<T>
    {
        /// <summary>What is to be selected as soon as there are items.</summary>
        private protected IList? _initSelectedItems;
        private SelectionList<int>? _indexes;
        private SelectionList<T>? _items;
        private SelectionList<object?>? _untypedItems;
        private EventHandler<SelectionModelSelectionChangedEventArgs>? _changed;
        private EventHandler<SelectionModelIndexesChangedEventArgs>? _indexesChanged;
        private PropertyChangedEventHandler? _propertyChanged;

        private protected SelectionModel(AvaloniaObject at) : base(at) { }

        public new IEnumerable? Source { get => base.Source; set => SetSource(value); }
        private protected virtual void SetSource(IEnumerable? value) => base.Source = value;

        private protected override void OnSourceChanging(ItemsSourceView<T>? items)
        {
            if (_initSelectedItems is not { } wanted || items is null) return;
            FerroImports.SelectionWants([.. wanted.Cast<object?>().Select(items.IndexOf)]);
            _initSelectedItems = null;
        }

        private protected override void Do(FerroSelect what, int first = 0, int last = 0)
        {
            if (what is >= FerroSelect.Select and <= FerroSelect.Clear) _initSelectedItems = null;
            base.Do(what, first, last);
        }

        public int SelectedIndex
        {
            get => Ask(FerroSelect.SelectedIndex);
            set
            {
                _initSelectedItems = null;
                SelectOne(value);
            }
        }

        private protected virtual void SelectOne(int index) => Do(FerroSelect.SetSelectedIndex, index);

        internal T? GetItemAt(int index) => index >= 0 && index < ItemsView?.Count ? ItemsView[index] : default;

        public IReadOnlyList<int> SelectedIndexes => _indexes ??= new(static index => index, At);
        public IReadOnlyList<T?> SelectedItems => ItemsView is null && _initSelectedItems is { } wanted ? [.. wanted.Cast<T?>()] : _items ??= new(GetItemAt, At);

        IReadOnlyList<object?> ISelectionModel.SelectedItems => SelectedItems as IReadOnlyList<object?> ?? (_untypedItems ??= new(index => GetItemAt(index), At));

        event EventHandler<SelectionModelSelectionChangedEventArgs>? ISelectionModel.SelectionChanged { add => _changed += value; remove => _changed -= value; }

        // FerroUI tells these only where somebody hears them.
        public event EventHandler<SelectionModelIndexesChangedEventArgs>? IndexesChanged { add => Watch(_indexesChanged += value); remove => Watch(_indexesChanged -= value); }
        public event PropertyChangedEventHandler? PropertyChanged { add => Watch(_propertyChanged += value); remove => Watch(_propertyChanged -= value); }
        private void Watch(Delegate? _) => Do(FerroSelect.Watch, HearsIndexes || _indexesChanged != null || _propertyChanged != null ? 1 : 0);

        public BatchUpdateOperation BatchUpdate() => new(this);

        protected void RaisePropertyChanged(string propertyName) => Raise(new PropertyChangedEventArgs(propertyName));
        private protected virtual void Raise(PropertyChangedEventArgs e) => _propertyChanged?.Invoke(this, e);
        protected override void OnIndexesChanged(int shiftIndex, int shiftDelta) => _indexesChanged?.Invoke(this, new(shiftIndex, shiftDelta));
        protected override void OnSelectionRemoved(int index, int count, IReadOnlyList<T> deselectedItems) => Do(FerroSelect.OnSelectionRemoved, index, count);

        internal void Raise(SelectionModelSelectionChangedEventArgs<T>? change)
        {
            if (change is null) return;
            SelectionChanged?.Invoke(this, change);
            _changed?.Invoke(this, change);
        }

        private protected bool IsHeard => SelectionChanged != null || _changed != null;
        /// <summary>Whether somebody has to be told what is selected. The lists read it from FerroUI.</summary>
        internal virtual bool IsFollowed => IsHeard || LostSelection != null || _indexesChanged != null || _propertyChanged != null;

        internal override void Told(FerroSelected what, ReadOnlySpan<IndexRange> joined, ReadOnlySpan<IndexRange> left, FerroChange flags)
        {
            switch (what)
            {
                case FerroSelected.Changed:
                    ResetLists();
                    if (IsHeard) Raise(Describe(joined, left, flags));
                    break;
                case FerroSelected.Reset: SourceReset?.Invoke(this, EventArgs.Empty); break;
                case FerroSelected.Lost: LostSelection?.Invoke(this, EventArgs.Empty); break;
                default:
                    base.Told(what, joined, left, flags);
                    if (what >= FerroSelected.Property) Raise(FerroSelection.Properties[what - FerroSelected.Property]);
                    break;
            }
        }

        internal void ResetLists()
        {
            _indexes?.RaiseCollectionReset();
            _items?.RaiseCollectionReset();
            _untypedItems?.RaiseCollectionReset();
        }

        /// <summary>A change as an event has it. The items that left the source with it are named by their places among those.</summary>
        private protected SelectionModelSelectionChangedEventArgs<T> Describe(ReadOnlySpan<IndexRange> joined, ReadOnlySpan<IndexRange> left, FerroChange flags)
        {
            var (selected, deselected, items) = (joined.ToArray(), left.ToArray(), ItemsView);
            T? At(int index) => index < items?.Count ? items[index] : default;
            var (now, before) = (new SelectionList<T>(At, null, selected), (flags & FerroChange.Unknown) != 0 ? new(static _ => default, null, deselected) : new SelectionList<T>(At, null, deselected));
            return (flags & FerroChange.Leaving) != 0 ? new(null, Indexes(selected), Leaving(left), now) : new(Indexes(deselected), Indexes(selected), before, now);
            static SelectionList<int> Indexes(IndexRange[] ranges) => new(static index => index, null, ranges);
        }
    }

    /// <summary>The model of a control, which FerroUI has with the control, and which list follows the other one: the selection the list of the selected items an application
    /// can change too, or that the selection. The list is there from when somebody asks for it, or when more than one item is selected; the control has a single one.</summary>
    internal sealed partial class InternalSelectionModel(SelectingItemsControl control) : SelectionModel<object?>(control)
    {
        private protected override NotifyCollectionChangedEventArgs? Change => control.Change;

        /// <summary>Selects what the list has, and takes out of it what is no item.</summary>
        private void SyncFromSelectedItems()
        {
            if (_skipSyncFromSelectedItems || ItemsView is not { } items || _writableSelectedItems is not { } list) return;
            int[] places = [.. list.Cast<object?>().Select(items.IndexOf)];
            for (int i = places.Length - 1; i >= 0; i--) if (places[i] < 0) list.RemoveAt(i);
            control.Take(places, 0, isAll: true);
        }

        /// <summary>The application changed the list.</summary>
        private void OnSelectedItemsCollectionChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            if (_ignoreSelectedItemsChanges || e.Action == NotifyCollectionChangedAction.Move) return;
            bool isAll = e.Action == NotifyCollectionChangedAction.Reset;
            if (isAll) _initSelectedItems = null;
            var (left, joined) = (e.OldItems?.Cast<object?>() ?? [], (isAll ? _writableSelectedItems : e.NewItems)?.Cast<object?>() ?? []);
            control.Take([.. left.Concat(joined).Select(item => ItemsView?.IndexOf(item) ?? -1)], e.OldItems?.Count ?? 0, isAll);
        }

        private protected override void SelectOne(int index) => control.Select(this, index);
        private protected override void PassSource()
        {
            control.TellSource();
            Do(FerroSelect.TakeSource);
            ShowSource();
        }

        /// <summary>The items are those the control has.</summary>
        internal void ShowSource()
        {
            var source = control.ItemsView.TryGetInitializedSource();
            if (Source != source) Show(source, source is null ? null : ItemsSourceView.GetOrCreate<object?>(source));
        }

        private protected override void Raise(PropertyChangedEventArgs e)
        {
            control.OnSelectionModelPropertyChanged(this, e);
            base.Raise(e);
        }

        internal override bool IsFollowed => _writableSelectedItems != null || base.IsFollowed;

        internal override void Told(FerroSelected what, ReadOnlySpan<IndexRange> joined, ReadOnlySpan<IndexRange> left, FerroChange flags)
        {
            switch (what)
            {
                case FerroSelected.Source: ShowSource(); break;
                case FerroSelected.Reset: control.OnItemsReset(this); break;
                case FerroSelected.Lost: control.OnSelectionModelLostSelection(this, EventArgs.Empty); break;
                case FerroSelected.Changed:
                    if ((flags & FerroChange.WithProperties) != 0)
                    {
                        Raise(FerroSelection.Properties[0]);
                        Raise(FerroSelection.Properties[1]);
                    }
                    ResetLists();
                    bool isListed = _writableSelectedItems != null && (flags & FerroChange.Listed) != 0;
                    if (_writableSelectedItems is null && Count > 1) _ = WritableSelectedItems;
                    // What came and went is described for those who want it.
                    bool isWanted = SelectingItemsControl.SelectionChangedEvent.ReachesAnybody;
                    var change = isListed || isWanted || IsHeard ? Describe(joined, left, flags) : null;
                    if (isListed) OnSelectionChanged(this, change!);
                    control.OnSelectionModelSelectionChanged(this, isWanted ? change : null);
                    Raise(change);
                    return;
            }
            base.Told(what, joined, left, flags);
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
            return before;
        }
    }
}

namespace Avalonia.Controls.Primitives
{
    /// <summary>FerroUI has the selection of the control, but for a model an application gives, which it asks. .NET has the items, the value of the selected one, and
    /// what waits for the end of an update.</summary>
    [global::FerroUI.Avalonia.Interop.FerroHears("SelectedValue", "SelectedValueBinding")]
    public unsafe partial class SelectingItemsControl
    {
        /// <summary>What an application overrides of selecting by an event.</summary>
        internal override bool ByEvent(FerroByEvent what, Visual of, RoutedEventArgs e) => what == FerroByEvent.Selects ? UpdateSelectionFromEvent((Control)of, e)
            : e is KeyEventArgs key ? ShouldTriggerSelection(of, key) : ShouldTriggerSelection(of, (PointerEventArgs)e);

        /// <summary>What the properties had that are told to be others.</summary>
        private object? _oldSelectedItem;
        private IList? _oldSelectedItems;
        /// <summary>What the model of an application has selected.</summary>
        private IList<object?> _selectedItemsSnapshot = Array.Empty<object?>();
        private bool _isGiven, _isReplaced;

        /// <summary>Has FerroUI change its selection, which knows of the items first.</summary>
        internal void Do(FerroSelect what, int first = 0, int last = 0)
        {
            if (what < FerroSelect.TakeSource) TellItems();
            FerroCalls.SelectionDo(FerroHandle, (int)what, first, last, -1);
        }

        /// <summary>Has FerroUI select what the list of the application has: the first <paramref name="left"/> indexes leave, or all, and those behind them join.</summary>
        internal void Take(ReadOnlySpan<int> indexes, int left, bool isAll)
        {
            TellItems();
            FerroCalls.SelectionTake(FerroHandle, indexes, left, isAll);
        }

        /// <summary>Gives FerroUI the model of an application: the object of FerroUI that has it, or the control for one that .NET is asked for. Null is a new one of the control.</summary>
        private void Give(ISelectionModel? model)
            => FerroCalls.SelectionGive(FerroHandle, model is null ? null : (void*)((model as ISelectionOwner)?.At ?? this).NativeAddress);

        /// <summary>Has FerroUI select one item, or none. It calls nobody back where nobody here hears of it: what is selected then is its answer.</summary>
        internal void Select(InternalSelectionModel model, int index)
        {
            TellItems();
            var item = model.GetItemAt(index);
            bool isTold = model != _selection || model.IsFollowed || _updateState != null || _selectedItemsBeforeReset != null || SelectionChangedEvent.ReachesAnybody
                || IsHeard(SelectedIndexProperty) || IsHeard(SelectedItemProperty) || IsHeardByOthers(SelectedValueProperty);
            var selecting = new Selecting { Index = index, IsTold = isTold ? 1 : 0, Value = SelectedValueBinding is null ? SelectedValueProperty.Slot.Address : null };
            FerroCalls.Select((void*)Address, &selecting);
            if (isTold || selecting.Index == _oldSelectedIndex) return;
            // Another one, as where the first is always selected.
            bool isWanted = selecting.Index == index;
            if (!isWanted) item = model.SelectedItem;
            if (!_isSelectionChangeActive && !(isWanted && PutAt(selecting.Place, item))) UpdateSelectedValueFromItem();
            var (oldIndex, oldItem) = (_oldSelectedIndex, _oldSelectedItem);
            (_oldSelectedIndex, _oldSelectedItem) = (selecting.Index, item);
            RaisePropertyChanged(SelectedIndexProperty, oldIndex, selecting.Index);
            RaisePropertyChanged(SelectedItemProperty, oldItem, item);
            model.ResetLists();
        }

        private protected override void OnItemsViewSourceChanged()
        {
            if (_isGiven) TellSource();
            if (_updateState is null) TryInitializeSelectionSource(_selection, true);
            base.OnItemsViewSourceChanged();
        }

        private void InitializeSelectionModel(ISelectionModel model)
        {
            bool isGiven = model is not InternalSelectionModel;
            if (!isGiven && _isReplaced) Give(null);
            if (_updateState is null) TryInitializeSelectionSource(model, false);
            (_oldSelectedIndex, _oldSelectedItem, _isGiven) = (model.SelectedIndex, model.SelectedItem, isGiven);
            if (isGiven)
            {
                _selectedItemsSnapshot = [.. model.SelectedItems];
                _items.PreCollectionChanged += OnItemsViewPreCollectionChanged;
                model.PropertyChanged += OnGivenPropertyChanged;
                model.SelectionChanged += OnSelectionModelSelectionChanged;
                model.LostSelection += OnSelectionModelLostSelection;
                Give(model);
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
            FerroCalls.SelectionEvent(FerroHandle, (int)what, indexes, joined);
        }

        private void OnGivenPropertyChanged(object? sender, PropertyChangedEventArgs e)
        {
            if (Array.FindIndex(FerroSelection.Properties, known => known.PropertyName == e.PropertyName) is >= 0 and var number) TellGiven(FerroSelected.Property + number, [], 0);
            OnSelectionModelPropertyChanged(sender, e);
        }

        internal override void ElementSelectionChanged(int what, ReadOnlySpan<int> joined, int joinedRanges, ReadOnlySpan<int> left, int leftRanges, int flags)
        {
            if (_selection is null) ((InternalSelectionModel)(_selection = CreateDefaultSelectionModel())).ShowSource();
            (_selection as InternalSelectionModel)?.Told((FerroSelected)what, MemoryMarshal.Cast<int, IndexRange>(joined), MemoryMarshal.Cast<int, IndexRange>(left), (FerroChange)flags);
        }

        internal void OnItemsReset(InternalSelectionModel model) => _selectedItemsBeforeReset = model.Restore(_oldSelectedItem);
    }
}
