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
using Avalonia.Input;
using Avalonia.Interactivity;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Controls
{
    public partial class SelectionChangedEventArgs
    {
        public SelectionChangedEventArgs(RoutedEvent routedEvent, IList removedItems, IList addedItems)
            : base(routedEvent)
        {
            RemovedItems = removedItems;
            AddedItems = addedItems;
        }
        protected internal SelectionChangedEventArgs() { }
        public IList AddedItems { get; } = Array.Empty<object>();
        public IList RemovedItems { get; } = Array.Empty<object>();
    }

    public partial class ItemsSourceView
    {
        private IList _source = Array.Empty<object?>();
        private INotifyCollectionChanged? _incc;

        public static ItemsSourceView Empty { get; } = new(Array.Empty<object?>());

        protected internal ItemsSourceView() { }

        internal ItemsSourceView(IEnumerable items)
        {
            SetSource(items);
        }

        internal void SetSource(IEnumerable? items)
        {
            if (_incc != null)
            {
                _incc.CollectionChanged -= OnInnerCollectionChanged;
                _incc = null;
            }

            if (items == null)
            {
                _source = Array.Empty<object?>();
            }
            else if (items is IList list)
            {
                _source = list;
            }
            else
            {
                var copy = new List<object?>();
                foreach (var item in items) copy.Add(item);
                _source = copy;
            }

            if (items is INotifyCollectionChanged incc)
            {
                _incc = incc;
                _incc.CollectionChanged += OnInnerCollectionChanged;
            }
        }

        private void OnInnerCollectionChanged(object? sender, NotifyCollectionChangedEventArgs e) => CollectionChanged?.Invoke(this, e);
        private protected void RaiseReset() => CollectionChanged?.Invoke(this, new(NotifyCollectionChangedAction.Reset));

        public int Count => _source.Count;
        public object? this[int index] => _source[index];
        public IList Source => _source;
        public event NotifyCollectionChangedEventHandler? CollectionChanged;

        public bool Contains(object? item) => _source.Contains(item);
        public object? GetAt(int index) => _source[index];
        public int IndexOf(object? item) => _source.IndexOf(item);

        public IEnumerator<object?> GetEnumerator()
        {
            for (int i = 0; i < _source.Count; i++)
                yield return _source[i];
        }

        IEnumerator IEnumerable.GetEnumerator() => GetEnumerator();
        object? IList.this[int index] { get => _source[index]; set => throw new NotSupportedException(); }
        bool IList.IsReadOnly => true;
        bool IList.IsFixedSize => true;
        int IList.Add(object? value) => throw new NotSupportedException();
        void IList.Clear() => throw new NotSupportedException();
        void IList.Insert(int index, object? value) => throw new NotSupportedException();
        void IList.Remove(object? value) => throw new NotSupportedException();
        void IList.RemoveAt(int index) => throw new NotSupportedException();
        object ICollection.SyncRoot => _source.SyncRoot;
        bool ICollection.IsSynchronized => _source.IsSynchronized;
        void ICollection.CopyTo(Array array, int index) => _source.CopyTo(array, index);

        public static ItemsSourceView GetOrCreate(IEnumerable? items)
            => items is ItemsSourceView existing ? existing : (items == null ? Empty : new ItemsSourceView(items));

        public static ItemsSourceView<T> GetOrCreate<T>(IEnumerable? items)
            => items is ItemsSourceView<T> existing ? existing : (items == null ? ItemsSourceView<T>.Empty : new ItemsSourceView<T>(items));

        public static ItemsSourceView<T> GetOrCreate<T>(IEnumerable<T>? items)
            => items is ItemsSourceView<T> existing ? existing : (items == null ? ItemsSourceView<T>.Empty : new ItemsSourceView<T>(items));
    }

    public sealed partial class ItemsSourceView<T>
    {
        public static new ItemsSourceView<T> Empty { get; } = new(Array.Empty<T>());
        internal ItemsSourceView() { }
        internal ItemsSourceView(IEnumerable items) : base(items) { }

        public new T this[int index]
        {
            get
            {
                var v = base[index];
                return v is T t ? t : default!;
            }
        }

        public new T GetAt(int index) => this[index];

        public new IEnumerator<T> GetEnumerator()
        {
            for (int i = 0; i < Count; i++)
                yield return this[i];
        }
    }

    public partial class ListBox
    {
        public static readonly DirectProperty<ListBox, IScrollable?> ScrollProperty =
            AvaloniaProperty.RegisterDirect<ListBox, IScrollable?>(nameof(Scroll), o => o.Scroll);

        public new static readonly DirectProperty<SelectingItemsControl, IList?> SelectedItemsProperty =
            SelectingItemsControl.SelectedItemsProperty;

        public new static readonly StyledProperty<SelectionMode> SelectionModeProperty =
            SelectingItemsControl.SelectionModeProperty;

        public new static readonly DirectProperty<SelectingItemsControl, ISelectionModel> SelectionProperty =
            SelectingItemsControl.SelectionProperty;

        private IScrollable? _scroll;

        public IScrollable? Scroll
        {
            get => _scroll;
            private set => SetAndRaise(ScrollProperty, ref _scroll, value);
        }

        public new IList? SelectedItems
        {
            get => base.SelectedItems;
            set => base.SelectedItems = value;
        }

        public new ISelectionModel Selection
        {
            get => base.Selection;
            set => base.Selection = value;
        }

        public new SelectionMode SelectionMode
        {
            get => base.SelectionMode;
            set => base.SelectionMode = value;
        }

        public void SelectAll() => Selection.SelectAll();
        public void UnselectAll() => Selection.Clear();

        protected override void OnApplyTemplate(TemplateAppliedEventArgs e)
        {
            base.OnApplyTemplate(e);
            Scroll = e.NameScope.Find<IScrollable>("PART_ScrollViewer");
        }

        protected override void OnKeyDown(KeyEventArgs e)
        {
            base.OnKeyDown(e);
        }

    }
}

namespace Avalonia.Controls.Selection
{
    public partial class SelectionModelIndexesChangedEventArgs
    {
        public SelectionModelIndexesChangedEventArgs(int startIndex, int delta)
        {
            StartIndex = startIndex;
            Delta = delta;
        }
        protected internal SelectionModelIndexesChangedEventArgs() { }
        public int StartIndex { get; }
        public int Delta { get; }
    }

    public abstract partial class SelectionModelSelectionChangedEventArgs
    {
        public IReadOnlyList<object?> DeselectedItems => GetUntypedDeselectedItems();
        public IReadOnlyList<object?> SelectedItems => GetUntypedSelectedItems();
    }

    public partial class SelectionModelSelectionChangedEventArgs<T>
    {
        private readonly IReadOnlyList<int> _deselectedIndexes;
        private readonly IReadOnlyList<int> _selectedIndexes;
        private readonly IReadOnlyList<T?> _deselectedItems;
        private readonly IReadOnlyList<T?> _selectedItems;

        public SelectionModelSelectionChangedEventArgs(
            IReadOnlyList<int>? deselectedIndices = null,
            IReadOnlyList<int>? selectedIndices = null,
            IReadOnlyList<T?>? deselectedItems = null,
            IReadOnlyList<T?>? selectedItems = null)
        {
            _deselectedIndexes = deselectedIndices ?? Array.Empty<int>();
            _selectedIndexes = selectedIndices ?? Array.Empty<int>();
            _deselectedItems = deselectedItems ?? Array.Empty<T?>();
            _selectedItems = selectedItems ?? Array.Empty<T?>();
        }

        protected internal SelectionModelSelectionChangedEventArgs()
            : this(null, null, null, null) { }

        public override IReadOnlyList<int> DeselectedIndexes => _deselectedIndexes;
        public new IReadOnlyList<T?> DeselectedItems => _deselectedItems;
        public override IReadOnlyList<int> SelectedIndexes => _selectedIndexes;
        public new IReadOnlyList<T?> SelectedItems => _selectedItems;

        protected override IReadOnlyList<object?> GetUntypedDeselectedItems()
            => _deselectedItems.Select(x => (object?)x).ToList();

        protected override IReadOnlyList<object?> GetUntypedSelectedItems()
            => _selectedItems.Select(x => (object?)x).ToList();
    }

    internal interface ISourceOfSelection
    {
        bool IsSourceChanging { get; }
    }

    public abstract partial class SelectionNodeBase<T> : ISourceOfSelection
    {
        private IEnumerable? _source;
        private ItemsSourceView<T>? _itemsView;
        private bool _rangesEnabled;
        internal readonly SortedSet<int> _selected = new();

        protected internal ItemsSourceView<T>? ItemsView
        {
            get => _itemsView;
            set => _itemsView = value;
        }

        protected bool RangesEnabled
        {
            get => _rangesEnabled;
            set => _rangesEnabled = value;
        }

        protected IEnumerable? Source
        {
            get => _source;
            set => SetSourceCore(value);
        }

        internal void SetSourceCore(IEnumerable? value)
        {
            if (ReferenceEquals(_source, value)) return;
            if (_itemsView != null)
                _itemsView.CollectionChanged -= OnSourceCollectionChangedHandler;

            _source = value;
            _itemsView = value != null ? ItemsSourceView.GetOrCreate<T>(value) : null;

            if (_itemsView != null)
                _itemsView.CollectionChanged += OnSourceCollectionChangedHandler;
        }

        /// <summary>The model follows a change of its source: FerroUI, which follows it too, is not told.</summary>
        bool ISourceOfSelection.IsSourceChanging => _isSourceChanging;
        private bool _isSourceChanging;

        private void OnSourceCollectionChangedHandler(object? sender, NotifyCollectionChangedEventArgs e)
        {
            _isSourceChanging = true;
            try
            {
                OnSourceCollectionChangeStarted();
                OnSourceCollectionChanged(e);
                OnSourceCollectionChangeFinished();
            }
            finally { _isSourceChanging = false; }
        }

        protected int CommitSelect(int begin, int end)
        {
            if (begin > end) (begin, end) = (end, begin);
            int added = 0;
            for (int i = begin; i <= end; i++)
            {
                if (_selected.Add(i)) added++;
            }
            return added;
        }

        protected int CommitDeselect(int begin, int end)
        {
            if (begin > end) (begin, end) = (end, begin);
            int removed = 0;
            for (int i = begin; i <= end; i++)
            {
                if (_selected.Remove(i)) removed++;
            }
            return removed;
        }
    }

    public partial class SelectionModel<T>
    {
        public partial struct BatchUpdateOperation
        {
            private SelectionModel<T>? _owner;
            public BatchUpdateOperation(SelectionModel<T> owner)
            {
                _owner = owner;
                _owner?.BeginBatchUpdate();
            }
            public void Dispose()
            {
                var o = _owner;
                _owner = null;
                o?.EndBatchUpdate();
            }
        }

        private bool _singleSelect = true;
        private int _selectedIndex = -1;
        private int _anchorIndex = -1;
        private int _batchDepth;
        private bool _sourceInitialized;
        private bool _hasPendingSelectedItem;
        private T? _pendingSelectedItem;
        private List<int>? _batchStartSelection;
        private Dictionary<int, T?>? _batchStartItems;
        private int _batchStartSelectedIndex = -1;
        private int _batchStartAnchorIndex = -1;
        private int _batchStartCount;
        private EventHandler<SelectionModelSelectionChangedEventArgs>? _untypedSelectionChanged;

        public SelectionModel()
        {
            RangesEnabled = true;
        }

        public SelectionModel(IEnumerable<T>? source) : this()
        {
            Source = source;
        }

        public int Count => _selected.Count;

        public bool SingleSelect
        {
            get => _singleSelect;
            set
            {
                if (_singleSelect == value) return;
                _singleSelect = value;
                if (value && _selected.Count > 1)
                {
                    int keep = SelectedIndex;
                    using (BatchUpdate())
                    {
                        var toRemove = _selected.Where(i => i != keep).ToList();
                        foreach (var idx in toRemove) _selected.Remove(idx);
                        _selectedIndex = keep;
                    }
                }
                RaisePropertyChanged(nameof(SingleSelect));
            }
        }

        public new IEnumerable? Source
        {
            get => base.Source;
            set
            {
                if (ReferenceEquals(base.Source, value)) return;

                bool hadSource = _sourceInitialized || base.Source != null;
                var oldItems = SnapshotSelectedItems();
                var oldIndexes = _selected.ToList();
                var oldSelIdx = _selectedIndex;
                var oldAnchor = _anchorIndex;
                var oldCount = Count;

                base.SetSourceCore(value);
                _sourceInitialized = value != null;
                RaisePropertyChanged(nameof(Source));

                if (!hadSource && value != null)
                {
                    if (_hasPendingSelectedItem)
                    {
                        var pending = _pendingSelectedItem;
                        _hasPendingSelectedItem = false;
                        _pendingSelectedItem = default;
                        _selected.Clear();
                        int found = pending != null && ItemsView != null ? ItemsView.IndexOf(pending) : -1;
                        if (found >= 0)
                        {
                            _selected.Add(found);
                            _selectedIndex = found;
                            _anchorIndex = found;
                        }
                        else
                        {
                            _selectedIndex = -1;
                            _anchorIndex = -1;
                        }
                        if (_selectedIndex != oldSelIdx) RaisePropertyChanged(nameof(SelectedIndex));
                        if (_anchorIndex != oldAnchor) RaisePropertyChanged(nameof(AnchorIndex));
                        if (Count != oldCount) RaisePropertyChanged(nameof(Count));
                        RaisePropertyChanged(nameof(SelectedItem));
                        RaisePropertyChanged(nameof(SelectedItems));
                        RaisePropertyChanged(nameof(SelectedIndexes));
                        return;
                    }

                    // Initializing source after pre-selection: retain valid indexes, remove invalid ones
                    int maxCount = ItemsView?.Count ?? 0;
                    var invalid = _selected.Where(i => i < 0 || i >= maxCount).ToList();
                    if (invalid.Count > 0)
                    {
                        foreach (var idx in invalid) _selected.Remove(idx);
                        if (_selectedIndex < 0 || !_selected.Contains(_selectedIndex))
                            _selectedIndex = _selected.Count > 0 ? _selected.Min : -1;
                        if (_anchorIndex >= maxCount || (_anchorIndex >= 0 && !_selected.Contains(_anchorIndex)))
                            _anchorIndex = _selected.Count > 0 ? _selected.Min : -1;
                        var deselectedItems = invalid.Select(_ => default(T)).ToList();
                        RaiseSelectionChanged(invalid, Array.Empty<int>(), deselectedItems, Array.Empty<T?>());
                    }
                    if (_selectedIndex != oldSelIdx) RaisePropertyChanged(nameof(SelectedIndex));
                    if (_anchorIndex != oldAnchor) RaisePropertyChanged(nameof(AnchorIndex));
                    if (Count != oldCount) RaisePropertyChanged(nameof(Count));
                    RaisePropertyChanged(nameof(SelectedItem));
                    RaisePropertyChanged(nameof(SelectedItems));
                    RaisePropertyChanged(nameof(SelectedIndexes));
                }
                else
                {
                    _hasPendingSelectedItem = false;
                    _pendingSelectedItem = default;
                    // Replacing source: reset selection
                    if (oldIndexes.Count > 0 || _selectedIndex != -1)
                    {
                        _selected.Clear();
                        _selectedIndex = -1;
                        _anchorIndex = -1;
                        RaiseSelectionChanged(oldIndexes, Array.Empty<int>(), oldItems, Array.Empty<T?>());
                        RaisePropertyChanged(nameof(SelectedIndex));
                        RaisePropertyChanged(nameof(SelectedItem));
                        RaisePropertyChanged(nameof(SelectedItems));
                        RaisePropertyChanged(nameof(SelectedIndexes));
                        RaisePropertyChanged(nameof(AnchorIndex));
                        RaisePropertyChanged(nameof(Count));
                    }
                    SourceReset?.Invoke(this, EventArgs.Empty);
                }
            }
        }

        public int AnchorIndex
        {
            get => _anchorIndex;
            set
            {
                if (ItemsView != null)
                {
                    if (value < -1 || value >= ItemsView.Count) value = -1;
                }
                else if (value < -1) value = -1;
                if (_anchorIndex != value)
                {
                    _anchorIndex = value;
                    if (_batchDepth == 0) RaisePropertyChanged(nameof(AnchorIndex));
                }
            }
        }

        public int SelectedIndex
        {
            get => _selectedIndex;
            set
            {
                _hasPendingSelectedItem = false;
                _pendingSelectedItem = default;
                if (value < 0 || (ItemsView != null && value >= ItemsView.Count))
                {
                    if (_selected.Count == 0 && _selectedIndex == -1) return;
                    using (BatchUpdate())
                    {
                        _selected.Clear();
                        _selectedIndex = -1;
                        if (value >= 0)
                            _anchorIndex = -1;
                    }
                    return;
                }

                using (BatchUpdate())
                {
                    _selected.Clear();
                    _selected.Add(value);
                    _selectedIndex = value;
                    _anchorIndex = value;
                }
            }
        }

        public IReadOnlyList<int> SelectedIndexes => _selected.ToList();

        public T? SelectedItem
        {
            get
            {
                if (ItemsView == null && _hasPendingSelectedItem)
                    return _pendingSelectedItem;
                int idx = SelectedIndex;
                return idx >= 0 ? GetItemAt(idx) : default;
            }
            set
            {
                if (ItemsView == null)
                {
                    _selected.Clear();
                    _selectedIndex = -1;
                    _anchorIndex = -1;
                    _hasPendingSelectedItem = value != null;
                    _pendingSelectedItem = value;
                    return;
                }
                if (value == null)
                {
                    SelectedIndex = -1;
                    return;
                }
                int idx = ItemsView.IndexOf(value);
                SelectedIndex = idx;
            }
        }

        public IReadOnlyList<T?> SelectedItems
        {
            get
            {
                var list = new List<T?>(_selected.Count);
                foreach (var idx in _selected)
                    list.Add(GetItemAt(idx));
                return list;
            }
        }

        object? ISelectionModel.SelectedItem
        {
            get => SelectedItem;
            set => SelectedItem = value is T t ? t : default;
        }

        IReadOnlyList<object?> ISelectionModel.SelectedItems
        {
            get
            {
                var list = new List<object?>(_selected.Count);
                foreach (var idx in _selected)
                    list.Add(GetItemAt(idx));
                return list;
            }
        }

        public event EventHandler<SelectionModelIndexesChangedEventArgs>? IndexesChanged;
        public event EventHandler? LostSelection;
        public event PropertyChangedEventHandler? PropertyChanged;
        public event EventHandler<SelectionModelSelectionChangedEventArgs<T>>? SelectionChanged;
        public event EventHandler? SourceReset;

        event EventHandler<SelectionModelSelectionChangedEventArgs>? ISelectionModel.SelectionChanged
        {
            add => _untypedSelectionChanged += value;
            remove => _untypedSelectionChanged -= value;
        }

        protected void RaisePropertyChanged(string propertyName)
            => PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(propertyName));

        public BatchUpdateOperation BatchUpdate() => new(this);

        public void BeginBatchUpdate()
        {
            if (_batchDepth++ == 0)
            {
                _batchStartSelection = _selected.ToList();
                _batchStartItems = new Dictionary<int, T?>();
                foreach (var idx in _batchStartSelection)
                    _batchStartItems[idx] = GetItemAt(idx);
                _batchStartSelectedIndex = _selectedIndex;
                _batchStartAnchorIndex = _anchorIndex;
                _batchStartCount = Count;
            }
        }

        public void EndBatchUpdate()
        {
            if (_batchDepth == 0)
                throw new InvalidOperationException("No batch update in progress.");
            if (--_batchDepth > 0)
                return;

            var before = _batchStartSelection ?? new List<int>();
            var beforeItems = _batchStartItems ?? new Dictionary<int, T?>();
            var beforeSet = new HashSet<int>(before);

            var deselectedIdx = new List<int>();
            var deselectedItems = new List<T?>();
            var selectedIdx = new List<int>();
            var selectedItems = new List<T?>();

            foreach (var idx in before)
            {
                if (!_selected.Contains(idx))
                {
                    deselectedIdx.Add(idx);
                    deselectedItems.Add(beforeItems.TryGetValue(idx, out var it) ? it : default);
                }
            }
            foreach (var idx in _selected)
            {
                if (!beforeSet.Contains(idx))
                {
                    selectedIdx.Add(idx);
                    selectedItems.Add(GetItemAt(idx));
                }
            }

            _batchStartSelection = null;
            _batchStartItems = null;

            bool selectionChanged = deselectedIdx.Count > 0 || selectedIdx.Count > 0;
            if (selectionChanged)
            {
                if (_selectedIndex != _batchStartSelectedIndex) RaisePropertyChanged(nameof(SelectedIndex));
                RaisePropertyChanged(nameof(SelectedItem));
                RaisePropertyChanged(nameof(SelectedIndexes));
                RaisePropertyChanged(nameof(SelectedItems));
                if (Count != _batchStartCount) RaisePropertyChanged(nameof(Count));
                if (_anchorIndex != _batchStartAnchorIndex) RaisePropertyChanged(nameof(AnchorIndex));
                RaiseSelectionChanged(deselectedIdx, selectedIdx, deselectedItems, selectedItems);
            }
            else if (_anchorIndex != _batchStartAnchorIndex)
            {
                RaisePropertyChanged(nameof(AnchorIndex));
            }
        }

        public bool IsSelected(int index) => _selected.Contains(index);

        public void Select(int index)
        {
            if (index < 0) return;
            if (ItemsView != null && index >= ItemsView.Count) return;
            _hasPendingSelectedItem = false;
            _pendingSelectedItem = default;

            using (BatchUpdate())
            {
                if (_singleSelect)
                {
                    _selected.Clear();
                    _selectedIndex = index;
                }
                else if (_selectedIndex < 0)
                {
                    _selectedIndex = index;
                }
                _selected.Add(index);
                _anchorIndex = index;
            }
        }

        public void Deselect(int index)
        {
            if (index < 0 || !_selected.Contains(index)) return;
            using (BatchUpdate())
            {
                _selected.Remove(index);
                if (_selectedIndex == index)
                    _selectedIndex = _selected.Count > 0 ? _selected.Min : -1;
                if (_selected.Count == 0)
                    _anchorIndex = -1;
            }
        }

        public void SelectRange(int start, int end)
        {
            if (start > end) (start, end) = (end, start);
            if (ItemsView != null)
            {
                if (ItemsView.Count == 0 || end < 0 || start >= ItemsView.Count)
                    return;
                start = Math.Clamp(start, 0, ItemsView.Count - 1);
                end = Math.Clamp(end, 0, ItemsView.Count - 1);
            }
            else
            {
                if (end < 0) return;
                if (start < 0) start = 0;
            }
            _hasPendingSelectedItem = false;
            _pendingSelectedItem = default;

            using (BatchUpdate())
            {
                if (_singleSelect)
                {
                    _selected.Clear();
                    _selected.Add(end);
                    _selectedIndex = end;
                }
                else
                {
                    for (int i = start; i <= end; i++)
                        _selected.Add(i);
                    if (_selectedIndex < 0) _selectedIndex = start;
                }
                if (_anchorIndex < 0) _anchorIndex = start;
            }
        }

        public void DeselectRange(int start, int end)
        {
            if (start > end) (start, end) = (end, start);
            using (BatchUpdate())
            {
                for (int i = start; i <= end; i++)
                    _selected.Remove(i);
                if (_selectedIndex >= start && _selectedIndex <= end)
                    _selectedIndex = _selected.Count > 0 ? _selected.Min : -1;
                if (_selected.Count == 0) _anchorIndex = -1;
            }
        }

        public void SelectAll()
        {
            if (ItemsView == null || ItemsView.Count == 0) return;
            if (_singleSelect) return;
            SelectRange(0, ItemsView.Count - 1);
        }

        public void Clear()
        {
            _hasPendingSelectedItem = false;
            _pendingSelectedItem = default;
            if (_selected.Count == 0 && _anchorIndex == -1 && _selectedIndex == -1) return;
            bool hadSelection = _selected.Count > 0;
            using (BatchUpdate())
            {
                _selected.Clear();
                _selectedIndex = -1;
                _anchorIndex = -1;
                if (hadSelection && _selected.Count == 0)
                    LostSelection?.Invoke(this, EventArgs.Empty);
            }
        }

        private T? GetItemAt(int index)
        {
            if (ItemsView != null && index >= 0 && index < ItemsView.Count)
                return ItemsView[index];
            return default;
        }

        private List<T?> SnapshotSelectedItems()
        {
            var res = new List<T?>(_selected.Count);
            foreach (var i in _selected) res.Add(GetItemAt(i));
            return res;
        }

        private void RaiseSelectionChanged(
            IReadOnlyList<int> deselectedIndexes,
            IReadOnlyList<int> selectedIndexes,
            IReadOnlyList<T?> deselectedItems,
            IReadOnlyList<T?> selectedItems)
        {
            var args = new SelectionModelSelectionChangedEventArgs<T>(deselectedIndexes, selectedIndexes, deselectedItems, selectedItems);
            SelectionChanged?.Invoke(this, args);
            _untypedSelectionChanged?.Invoke(this, args);
        }

        protected override void OnSourceReset()
        {
            bool hadSelection = _selected.Count > 0 || _selectedIndex != -1 || _anchorIndex != -1;
            int oldSelIdx = _selectedIndex;
            int oldAnchor = _anchorIndex;
            int oldCount = Count;

            _selected.Clear();
            _selectedIndex = -1;
            _anchorIndex = -1;

            if (hadSelection)
            {
                if (oldSelIdx != -1) RaisePropertyChanged(nameof(SelectedIndex));
                RaisePropertyChanged(nameof(SelectedItem));
                RaisePropertyChanged(nameof(SelectedIndexes));
                RaisePropertyChanged(nameof(SelectedItems));
                if (oldCount != 0) RaisePropertyChanged(nameof(Count));
                if (oldAnchor != -1) RaisePropertyChanged(nameof(AnchorIndex));
            }

            SourceReset?.Invoke(this, EventArgs.Empty);
        }

        protected override void OnSourceCollectionChanged(NotifyCollectionChangedEventArgs e)
        {
            switch (e.Action)
            {
                case NotifyCollectionChangedAction.Add:
                {
                    int addIndex = e.NewStartingIndex;
                    int addCount = e.NewItems?.Count ?? 0;
                    if (addIndex >= 0 && addCount > 0)
                    {
                        var shifted = _selected.Where(i => i >= addIndex).ToList();
                        if (ItemsView != null)
                        {
                            if ((_selectedIndex >= addIndex && _selectedIndex + addCount >= ItemsView.Count) ||
                                (_anchorIndex >= addIndex && _anchorIndex + addCount >= ItemsView.Count) ||
                                (shifted.Count > 0 && shifted[^1] + addCount >= ItemsView.Count))
                            {
                                break;
                            }
                        }

                        var oldSelIdx = _selectedIndex;
                        var oldAnchor = _anchorIndex;
                        if (shifted.Count > 0)
                        {
                            foreach (var i in shifted) _selected.Remove(i);
                            foreach (var i in shifted) _selected.Add(i + addCount);
                            if (_selectedIndex >= addIndex) _selectedIndex += addCount;
                            if (_anchorIndex >= addIndex) _anchorIndex += addCount;
                            IndexesChanged?.Invoke(this, new SelectionModelIndexesChangedEventArgs(addIndex, addCount));
                            if (_selectedIndex != oldSelIdx) RaisePropertyChanged(nameof(SelectedIndex));
                            RaisePropertyChanged(nameof(SelectedIndexes));
                            if (_anchorIndex != oldAnchor) RaisePropertyChanged(nameof(AnchorIndex));
                        }
                    }
                    break;
                }
                case NotifyCollectionChangedAction.Remove:
                {
                    int remIndex = e.OldStartingIndex;
                    int remCount = e.OldItems?.Count ?? 0;
                    if (remIndex >= 0 && remCount > 0)
                    {
                        int oldSelIdx = _selectedIndex;
                        int oldAnchor = _anchorIndex;
                        int oldCount = Count;

                        var removedItems = new List<T?>();
                        for (int k = 0; k < remCount; k++)
                        {
                            int idx = remIndex + k;
                            if (_selected.Remove(idx))
                                removedItems.Add(e.OldItems![k] is T t ? t : default);
                        }

                        var shifted = _selected.Where(i => i >= remIndex + remCount).ToList();
                        if (shifted.Count > 0)
                        {
                            foreach (var i in shifted) _selected.Remove(i);
                            foreach (var i in shifted) _selected.Add(i - remCount);
                        }

                        if (_selectedIndex >= remIndex && _selectedIndex < remIndex + remCount)
                            _selectedIndex = _selected.Count > 0 ? _selected.Min : -1;
                        else if (_selectedIndex >= remIndex + remCount)
                            _selectedIndex -= remCount;

                        if (_anchorIndex >= remIndex && _anchorIndex < remIndex + remCount)
                            _anchorIndex = _selected.Count > 0 ? _selected.Min : -1;
                        else if (_anchorIndex >= remIndex + remCount)
                            _anchorIndex -= remCount;

                        if (shifted.Count > 0)
                            IndexesChanged?.Invoke(this, new SelectionModelIndexesChangedEventArgs(remIndex, -remCount));

                        var reselectedIndexes = new List<int>();
                        var reselectedItems = new List<T?>();

                        if (removedItems.Count > 0 && _selected.Count == 0 && LostSelection != null)
                        {
                            var prevCount = _batchDepth;
                            _batchDepth++;
                            try
                            {
                                LostSelection.Invoke(this, EventArgs.Empty);
                            }
                            finally
                            {
                                _batchDepth = prevCount;
                            }
                            foreach (var idx in _selected)
                            {
                                reselectedIndexes.Add(idx);
                                reselectedItems.Add(GetItemAt(idx));
                            }
                        }

                        if (removedItems.Count > 0 || reselectedIndexes.Count > 0)
                            RaiseSelectionChanged(Array.Empty<int>(), reselectedIndexes, removedItems, reselectedItems);

                        if (_selectedIndex != oldSelIdx) RaisePropertyChanged(nameof(SelectedIndex));
                        if (removedItems.Count > 0 || reselectedIndexes.Count > 0)
                        {
                            RaisePropertyChanged(nameof(SelectedItem));
                            RaisePropertyChanged(nameof(SelectedItems));
                        }
                        if (removedItems.Count > 0 || shifted.Count > 0 || reselectedIndexes.Count > 0)
                            RaisePropertyChanged(nameof(SelectedIndexes));
                        if (Count != oldCount) RaisePropertyChanged(nameof(Count));
                        if (_anchorIndex != oldAnchor) RaisePropertyChanged(nameof(AnchorIndex));
                    }
                    break;
                }
                case NotifyCollectionChangedAction.Replace:
                {
                    int repIndex = e.NewStartingIndex >= 0 ? e.NewStartingIndex : e.OldStartingIndex;
                    int count = e.OldItems?.Count ?? 0;
                    int oldSelIdx = _selectedIndex;
                    var deselectedItems = new List<T?>();
                    for (int k = 0; k < count; k++)
                    {
                        int idx = repIndex + k;
                        if (_selected.Remove(idx))
                        {
                            deselectedItems.Add(e.OldItems![k] is T t ? t : default);
                        }
                    }
                    if (deselectedItems.Count > 0)
                    {
                        int oldAnchor = _anchorIndex;
                        if (_selectedIndex >= repIndex && _selectedIndex < repIndex + count)
                            _selectedIndex = _selected.Count > 0 ? _selected.Min : -1;
                        if (_anchorIndex >= repIndex && _anchorIndex < repIndex + count)
                            _anchorIndex = _selected.Count > 0 ? _selected.Min : -1;
                        if (_selected.Count == 0) _anchorIndex = -1;
                        RaiseSelectionChanged(Array.Empty<int>(), Array.Empty<int>(), deselectedItems, Array.Empty<T?>());
                        if (_selectedIndex != oldSelIdx) RaisePropertyChanged(nameof(SelectedIndex));
                        if (_anchorIndex != oldAnchor) RaisePropertyChanged(nameof(AnchorIndex));
                        RaisePropertyChanged(nameof(SelectedItem));
                        RaisePropertyChanged(nameof(SelectedIndexes));
                        RaisePropertyChanged(nameof(SelectedItems));
                        RaisePropertyChanged(nameof(Count));
                        if (_selected.Count == 0) LostSelection?.Invoke(this, EventArgs.Empty);
                    }
                    break;
                }
                case NotifyCollectionChangedAction.Move:
                {
                    int oldIdx = e.OldStartingIndex;
                    int newIdx = e.NewStartingIndex;
                    int count = e.OldItems?.Count ?? 1;
                    if (oldIdx >= 0 && newIdx >= 0 && oldIdx != newIdx)
                    {
                        int oldSelIdx = _selectedIndex;
                        int oldAnchor = _anchorIndex;
                        int oldCount = Count;
                        int insertIdx = newIdx > oldIdx ? newIdx - (count - 1) : newIdx;

                        var removedItems = new List<T?>();
                        for (int k = 0; k < count; k++)
                        {
                            int idx = oldIdx + k;
                            if (_selected.Remove(idx))
                                removedItems.Add(e.OldItems != null && k < e.OldItems.Count && e.OldItems[k] is T t ? t : default);
                        }

                        var afterRemove = new SortedSet<int>();
                        foreach (var idx in _selected)
                            afterRemove.Add(idx >= oldIdx + count ? idx - count : idx);

                        var afterAdd = new SortedSet<int>();
                        foreach (var idx in afterRemove)
                            afterAdd.Add(idx >= insertIdx ? idx + count : idx);

                        _selected.Clear();
                        foreach (var idx in afterAdd) _selected.Add(idx);

                        if (_selectedIndex >= oldIdx && _selectedIndex < oldIdx + count)
                            _selectedIndex = _selected.Count > 0 ? _selected.Min : -1;
                        else if (_selectedIndex >= oldIdx + count)
                        {
                            int s = _selectedIndex - count;
                            _selectedIndex = s >= insertIdx ? s + count : s;
                        }
                        else if (_selectedIndex >= insertIdx)
                            _selectedIndex += count;

                        if (_anchorIndex >= oldIdx && _anchorIndex < oldIdx + count)
                            _anchorIndex = _selected.Count > 0 ? _selected.Min : -1;
                        else if (_anchorIndex >= oldIdx + count)
                        {
                            int a = _anchorIndex - count;
                            _anchorIndex = a >= insertIdx ? a + count : a;
                        }
                        else if (_anchorIndex >= insertIdx)
                            _anchorIndex += count;

                        var reselectedIndexes = new List<int>();
                        var reselectedItems = new List<T?>();
                        if (removedItems.Count > 0 && _selected.Count == 0 && LostSelection != null)
                        {
                            var prevCount = _batchDepth;
                            _batchDepth++;
                            try { LostSelection.Invoke(this, EventArgs.Empty); }
                            finally { _batchDepth = prevCount; }
                            foreach (var idx in _selected)
                            {
                                reselectedIndexes.Add(idx);
                                reselectedItems.Add(GetItemAt(idx));
                            }
                        }

                        if (removedItems.Count > 0 || reselectedIndexes.Count > 0)
                            RaiseSelectionChanged(Array.Empty<int>(), reselectedIndexes, removedItems, reselectedItems);

                        if (_selectedIndex != oldSelIdx) RaisePropertyChanged(nameof(SelectedIndex));
                        if (removedItems.Count > 0 || reselectedIndexes.Count > 0)
                        {
                            RaisePropertyChanged(nameof(SelectedItem));
                            RaisePropertyChanged(nameof(SelectedItems));
                        }
                        RaisePropertyChanged(nameof(SelectedIndexes));
                        if (Count != oldCount) RaisePropertyChanged(nameof(Count));
                        if (_anchorIndex != oldAnchor) RaisePropertyChanged(nameof(AnchorIndex));
                    }
                    break;
                }
                case NotifyCollectionChangedAction.Reset:
                {
                    OnSourceReset();
                    break;
                }
            }
        }
    }
}

namespace Avalonia.Controls.Primitives
{
    public partial class TabStrip
    {
    }

    public partial class SelectingItemsControl
    {
        private ISelectionModel? _selection;
        private bool _syncingSelection;
        private IList? _selectedItems;
        /// <summary>The list follows the selection or the selection the list: what is heard of the other one is the answer to it.</summary>
        private bool _isFollowing;
        private bool _hasPendingSelectedValue;
        private object? _pendingSelectedValue;

        static SelectingItemsControl()
        {
            SelectedItemProperty.OverrideMetadata<SelectingItemsControl>(
                new DirectPropertyMetadata<object>(enableDataValidation: true));
            // FerroUI knows an item by its index only.
            SelectedItemProperty.KeepManaged();
            SelectedValueProperty.KeepManaged();
            // The selection goes over as a whole.
            SelectedIndexProperty.KeepManaged();
        }

        public SelectingItemsControl()
        {
            InitSelectionModel(new SelectionModel<object?>());
        }

        private bool _isAdopting;
        private bool _isResetting;
        private (int[] Ranges, int SelectedIndex, int Anchor)? _reported;

        /// <summary>Other items have no selection in FerroUI: they get the one of the model, or the one FerroUI makes
        /// where there is always a selection.</summary>
        private protected override void ResetItems(ulong handle)
        {
            _isResetting = true;
            _reported = null;
            try { base.ResetItems(handle); }
            finally { _isResetting = false; }
            if (_selection is { Count: > 0 }) SendSelection();
            else if (_reported is { } reported) AdoptSelection(reported.Ranges, reported.SelectedIndex, reported.Anchor);
        }

        internal override void ElementSelectionChanged(ReadOnlySpan<int> ranges, int selectedIndex, int anchor)
        {
            if (_isResetting) _reported = (ranges.ToArray(), selectedIndex, anchor);
            else AdoptSelection(ranges, selectedIndex, anchor);
        }

        /// <summary>The selection of a model as pairs of a first and a last index.</summary>
        private static List<int> RangesOf(ISelectionModel selection)
        {
            var ranges = new List<int>(2);
            foreach (var index in selection.SelectedIndexes)
            {
                if (ranges.Count > 0 && ranges[^1] + 1 == index) ranges[^1] = index;
                else { ranges.Add(index); ranges.Add(index); }
            }
            return ranges;
        }

        private void AdoptSelection(ReadOnlySpan<int> ranges, int selectedIndex, int anchor)
        {
            var selection = Selection;
            var before = System.Runtime.InteropServices.CollectionsMarshal.AsSpan(RangesOf(selection));
            if (before.SequenceEqual(ranges) && selection.SelectedIndex == selectedIndex) return;
            bool adopting = _isAdopting;
            _isAdopting = true;
            try
            {
                using var batch = new SelectionBatch(selection);
                selection.Clear();
                if (selectedIndex >= 0) selection.Select(selectedIndex);
                for (int i = 0; i + 1 < ranges.Length; i += 2) selection.SelectRange(ranges[i], ranges[i + 1]);
                selection.AnchorIndex = anchor;
            }
            finally { _isAdopting = adopting; }
        }

        private readonly struct SelectionBatch : IDisposable
        {
            private readonly ISelectionModel _selection;
            public SelectionBatch(ISelectionModel selection) { _selection = selection; selection.BeginBatchUpdate(); }
            public void Dispose() => _selection.EndBatchUpdate();
        }

        private void SendSelection()
        {
            var handle = FerroHandle;
            if (_isAdopting || _isResetting || handle == 0 || !FerroNative.IsAvailable || _selection is not { } selection) return;
            if (selection is ISourceOfSelection { IsSourceChanging: true }) return;
            var ranges = RangesOf(selection);
            FerroElementBridge.SetSelection(handle, System.Runtime.InteropServices.CollectionsMarshal.AsSpan(ranges), selection.SelectedIndex, selection.AnchorIndex);
        }

        protected bool AlwaysSelected => SelectionMode.HasFlag(SelectionMode.AlwaysSelected);

        protected ISelectionModel Selection
        {
            get => _selection ??= CreateDefaultSelectionModel();
            set
            {
                if (ReferenceEquals(_selection, value)) return;
                var old = _selection;
                InitSelectionModel(value ?? new SelectionModel<object?>());
                RaisePropertyChanged(SelectionProperty, old, _selection);
            }
        }

        private ISelectionModel CreateDefaultSelectionModel()
        {
            var sm = new SelectionModel<object?>();
            InitSelectionModel(sm);
            return sm;
        }

        private void InitSelectionModel(ISelectionModel model)
        {
            if (_selection != null)
            {
                _selection.SelectionChanged -= OnSelectionModelSelectionChanged;
                _selection.LostSelection -= OnSelectionModelLostSelection;
                _selection.PropertyChanged -= OnSelectionModelPropertyChanged;
                _selection.IndexesChanged -= OnSelectionModelIndexesChanged;
            }
            _selection = model;
            _selection.SingleSelect = !SelectionMode.HasFlag(SelectionMode.Multiple);
            _selection.Source = EffectiveSource();
            _selection.SelectionChanged += OnSelectionModelSelectionChanged;
            _selection.LostSelection += OnSelectionModelLostSelection;
            _selection.PropertyChanged += OnSelectionModelPropertyChanged;
            _selection.IndexesChanged += OnSelectionModelIndexesChanged;
            SyncPropertiesFromSelection();
            SendSelection();
        }

        private void OnSelectionModelPropertyChanged(object? sender, PropertyChangedEventArgs e)
        {
            if (_syncingSelection) return;
            if (e.PropertyName == nameof(ISelectionModel.SelectedIndex) ||
                e.PropertyName == nameof(ISelectionModel.SelectedItem) ||
                string.IsNullOrEmpty(e.PropertyName))
            {
                if (e.PropertyName == nameof(ISelectionModel.SelectedIndex)) SendSelection();
                SyncPropertiesFromSelection(syncSelectedItemsList: false);
            }
        }

        private void OnSelectionModelIndexesChanged(object? sender, SelectionModelIndexesChangedEventArgs e)
        {
            if (!_syncingSelection)
                SyncPropertiesFromSelection(syncSelectedItemsList: false);
        }

        private IEnumerable? EffectiveSource()
            => ItemsSource ?? (IEnumerable?)Items;

        /// <summary>The selected items, as a list that can be changed too.</summary>
        protected IList? SelectedItems
        {
            get
            {
                if (_selectedItems is null) HaveSelectedItems(new AvaloniaList<object?>(Selection.SelectedItems));
                return _selectedItems;
            }
            set
            {
                var before = _selectedItems;
                if (before != null && ReferenceEquals(before, value)) return;
                HaveSelectedItems(value ?? new AvaloniaList<object?>());
                Follow(SelectFromList);
                SyncPropertiesFromSelection(syncSelectedItemsList: false);
                RaisePropertyChanged(SelectedItemsProperty, before!, _selectedItems!);
            }
        }

        private void HaveSelectedItems(IList list)
        {
            if (_selectedItems is INotifyCollectionChanged before) before.CollectionChanged -= OnSelectedItemsChanged;
            _selectedItems = list;
            if (list is INotifyCollectionChanged now) now.CollectionChanged += OnSelectedItemsChanged;
        }

        private void Follow(Action change)
        {
            if (_isFollowing) return;
            _isFollowing = true;
            try { change(); }
            finally { _isFollowing = false; }
        }

        private void SelectFromList()
        {
            using (Selection.BatchUpdate())
            {
                Selection.Clear();
                Select(_selectedItems!, isSelected: true);
            }
        }

        private void Select(IList items, bool isSelected)
        {
            var source = ItemsSourceView.GetOrCreate(EffectiveSource());
            foreach (var item in items)
                if (source.IndexOf(item) is >= 0 and var index)
                    if (isSelected) Selection.Select(index);
                    else Selection.Deselect(index);
        }

        private void OnSelectedItemsChanged(object? sender, NotifyCollectionChangedEventArgs e) => Follow(() =>
        {
            if (e.Action == NotifyCollectionChangedAction.Reset) SelectFromList();
            else if (e.Action != NotifyCollectionChangedAction.Move)
                using (Selection.BatchUpdate())
                {
                    if (e.OldItems != null) Select(e.OldItems, isSelected: false);
                    if (e.NewItems != null) Select(e.NewItems, isSelected: true);
                }
        });

        public static bool GetIsSelected(Control control) => control.GetValue(IsSelectedProperty);
        public static void SetIsSelected(Control control, bool value) => control.SetValue(IsSelectedProperty, value);

        private void OnSelectionModelLostSelection(object? sender, EventArgs e) => SendSelection();

        private void OnSelectionModelSelectionChanged(object? sender, SelectionModelSelectionChangedEventArgs e)
        {
            SendSelection();
            if (_selectedItems is { IsReadOnly: false, IsFixedSize: false } list) Follow(() =>
            {
                foreach (var item in e.DeselectedItems) list.Remove(item);
                foreach (var item in e.SelectedItems) list.Add(item);
            });
            SyncPropertiesFromSelection(syncSelectedItemsList: false);
            var args = new SelectionChangedEventArgs(
                SelectionChangedEvent,
                e.DeselectedItems.ToList(),
                e.SelectedItems.ToList())
            {
                Source = this,
            };
            RaiseEvent(args);
        }

        private void SyncPropertiesFromSelection(bool syncSelectedItemsList = true)
        {
            if (_syncingSelection) return;
            _syncingSelection = true;
            try
            {
                var sm = _selection;
                if (sm == null) return;
                SetCurrentValue(SelectedIndexProperty, sm.SelectedIndex);
                SetCurrentValue(SelectedItemProperty, sm.SelectedItem!);
                if (!_hasPendingSelectedValue)
                    SetCurrentValue(SelectedValueProperty, EvaluateSelectedValue(sm.SelectedItem)!);
                if (syncSelectedItemsList && _selectedItems is { IsReadOnly: false, IsFixedSize: false } list && !list.Cast<object?>().SequenceEqual(sm.SelectedItems)) Follow(() =>
                {
                    list.Clear();
                    foreach (var item in sm.SelectedItems) list.Add(item);
                });
            }
            finally { _syncingSelection = false; }
        }

        private object? EvaluateSelectedValue(object? item)
        {
            if (item == null) return null;
            var binding = SelectedValueBinding;
            if (binding == null) return item;
            if (binding is ReflectionBinding rb && !string.IsNullOrEmpty(rb.Path))
                return EvaluateSimplePath(item, rb.Path);
            var pathProp = binding.GetType().GetProperty("Path");
            if (pathProp?.GetValue(binding) is string p && !string.IsNullOrEmpty(p))
                return EvaluateSimplePath(item, p);
            return item;
        }

        private static object? EvaluateSimplePath(object root, string path)
        {
            object? cur = root;
            foreach (var seg in path.Split('.'))
            {
                if (cur == null) return null;
                var prop = cur.GetType().GetProperty(seg);
                if (prop == null) return null;
                cur = prop.GetValue(cur);
            }
            return cur;
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            // The model first: FerroUI gets the items with their selection.
            if (change.Property == ItemsSourceProperty && !_syncingSelection)
            {
                _isResetting = true;
                try { Selection.Source = EffectiveSource(); }
                finally { _isResetting = false; }
            }
            base.OnPropertyChanged(change);
            if (_syncingSelection) return;

            if (change.Property == ItemsSourceProperty)
            {
                if (_hasPendingSelectedValue)
                {
                    var pendingVal = _pendingSelectedValue;
                    _hasPendingSelectedValue = false;
                    _pendingSelectedValue = null;
                    int found = FindIndexBySelectedValue(pendingVal);
                    if (found >= 0)
                    {
                        _syncingSelection = true;
                        try { Selection.SelectedIndex = found; }
                        finally { _syncingSelection = false; }
                    }
                    else
                    {
                        _syncingSelection = true;
                        try { SetCurrentValue(SelectedValueProperty, null!); }
                        finally { _syncingSelection = false; }
                    }
                }
                SyncPropertiesFromSelection();
            }
            else if (change.Property == SelectionModeProperty)
            {
                Selection.SingleSelect = !SelectionMode.HasFlag(SelectionMode.Multiple);
            }
            else if (change.Property == SelectedIndexProperty && change.NewValue is int idx)
            {
                _hasPendingSelectedValue = false;
                _pendingSelectedValue = null;
                _syncingSelection = true;
                try { Selection.SelectedIndex = idx; }
                finally { _syncingSelection = false; }
                SyncPropertiesFromSelection();
            }
            else if (change.Property == SelectedItemProperty)
            {
                _hasPendingSelectedValue = false;
                _pendingSelectedValue = null;
                _syncingSelection = true;
                try { Selection.SelectedItem = change.NewValue; }
                finally { _syncingSelection = false; }
                SyncPropertiesFromSelection();
            }
            else if (change.Property == SelectedValueBindingProperty)
            {
                if (!_hasPendingSelectedValue && Selection.SelectedIndex >= 0)
                {
                    _syncingSelection = true;
                    try { SetCurrentValue(SelectedValueProperty, EvaluateSelectedValue(Selection.SelectedItem)!); }
                    finally { _syncingSelection = false; }
                }
            }
            else if (change.Property == SelectedValueProperty)
            {
                var targetVal = SelectedValue;
                if (ItemsSource == null && Items.Count == 0)
                {
                    _hasPendingSelectedValue = targetVal != null;
                    _pendingSelectedValue = targetVal;
                    return;
                }
                _hasPendingSelectedValue = false;
                _pendingSelectedValue = null;
                int found = targetVal == null ? -1 : FindIndexBySelectedValue(targetVal);
                if (found != Selection.SelectedIndex)
                {
                    _syncingSelection = true;
                    try { Selection.SelectedIndex = found; }
                    finally { _syncingSelection = false; }
                    SyncPropertiesFromSelection();
                }
            }
        }

        private int FindIndexBySelectedValue(object? targetVal)
        {
            if (targetVal == null) return -1;
            var view = ItemsSourceView.GetOrCreate(EffectiveSource());
            for (int i = 0; i < view.Count; i++)
            {
                if (Equals(EvaluateSelectedValue(view[i]), targetVal))
                    return i;
            }
            return -1;
        }
    }
}
