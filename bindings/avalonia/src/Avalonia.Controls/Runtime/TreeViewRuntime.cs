#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.Specialized;
using Avalonia.Collections;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.LogicalTree;
using Avalonia.VisualTree;

namespace Avalonia.Controls
{
    public partial class TreeView
    {
        private object? _selectedItem;
        private IList? _selectedItems;
        private bool _updatingSelection;

        public TreeView()
        {
            var list = new AvaloniaList<object?>();
            list.CollectionChanged += OnSelectedItemsCollectionChanged;
            _selectedItems = list;
        }

        public bool AutoScrollToSelectedItem
        {
            get => GetValue(AutoScrollToSelectedItemProperty);
            set => SetValue(AutoScrollToSelectedItemProperty, value);
        }

        public SelectionMode SelectionMode
        {
            get => GetValue(SelectionModeProperty);
            set => SetValue(SelectionModeProperty, value);
        }

        public object? SelectedItem
        {
            get => _selectedItem;
            set
            {
                if (ReferenceEquals(_selectedItem, value) || Equals(_selectedItem, value))
                    return;
                var oldItem = _selectedItem;
                _updatingSelection = true;
                var removed = new List<object?>();
                var added = new List<object?>();
                try
                {
                    if (_selectedItems != null)
                    {
                        foreach (var x in _selectedItems)
                        {
                            removed.Add(x);
                            SetItemSelectedState(x, false);
                        }
                        _selectedItems.Clear();
                        if (value != null)
                        {
                            _selectedItems.Add(value);
                            added.Add(value);
                            SetItemSelectedState(value, true);
                        }
                    }
                    else if (value != null)
                    {
                        added.Add(value);
                        SetItemSelectedState(value, true);
                    }
                    _selectedItem = value;
                }
                finally
                {
                    _updatingSelection = false;
                }
                RaisePropertyChanged(SelectedItemProperty, oldItem!, value!);
                RaiseSelectionChanged(removed, added);
            }
        }

        public IList SelectedItems
        {
            get
            {
                if (_selectedItems == null)
                {
                    var list = new AvaloniaList<object?>();
                    list.CollectionChanged += OnSelectedItemsCollectionChanged;
                    _selectedItems = list;
                }
                return _selectedItems;
            }
            set
            {
                if (ReferenceEquals(_selectedItems, value)) return;
                if (_selectedItems is INotifyCollectionChanged oldIncc)
                    oldIncc.CollectionChanged -= OnSelectedItemsCollectionChanged;
                var old = _selectedItems;
                var removed = new List<object?>();
                if (old != null)
                {
                    foreach (var x in old)
                    {
                        removed.Add(x);
                        SetItemSelectedState(x, false);
                    }
                }
                _selectedItems = value ?? new AvaloniaList<object?>();
                if (_selectedItems is INotifyCollectionChanged newIncc)
                    newIncc.CollectionChanged += OnSelectedItemsCollectionChanged;
                var added = new List<object?>();
                foreach (var x in _selectedItems)
                {
                    added.Add(x);
                    SetItemSelectedState(x, true);
                }
                var prevSel = _selectedItem;
                _selectedItem = _selectedItems.Count > 0 ? _selectedItems[0] : null;
                RaisePropertyChanged(SelectedItemsProperty, old!, _selectedItems);
                if (!Equals(prevSel, _selectedItem))
                    RaisePropertyChanged(SelectedItemProperty, prevSel!, _selectedItem!);
                if (removed.Count > 0 || added.Count > 0)
                    RaiseSelectionChanged(removed, added);
            }
        }

        public event EventHandler<SelectionChangedEventArgs>? SelectionChanged
        {
            add => AddHandler(SelectingItemsControl.SelectionChangedEvent, value);
            remove => RemoveHandler(SelectingItemsControl.SelectionChangedEvent, value);
        }

        private void OnSelectedItemsCollectionChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            if (_updatingSelection) return;
            var removed = new List<object?>();
            var added = new List<object?>();
            _updatingSelection = true;
            try
            {
                if (e.Action == NotifyCollectionChangedAction.Reset)
                {
                    foreach (var tvi in EnumerateAllTreeViewItems(this))
                    {
                        if (tvi.IsSelected)
                        {
                            removed.Add(tvi);
                            tvi.SetIsSelectedFromTree(false);
                        }
                    }
                    if (_selectedItems != null)
                    {
                        foreach (var x in _selectedItems)
                        {
                            added.Add(x);
                            SetItemSelectedState(x, true);
                        }
                    }
                }
                else
                {
                    if (e.OldItems != null)
                    {
                        foreach (var x in e.OldItems)
                        {
                            removed.Add(x);
                            SetItemSelectedState(x, false);
                        }
                    }
                    if (e.NewItems != null)
                    {
                        foreach (var x in e.NewItems)
                        {
                            added.Add(x);
                            SetItemSelectedState(x, true);
                        }
                    }
                }
                var prevSel = _selectedItem;
                _selectedItem = _selectedItems != null && _selectedItems.Count > 0 ? _selectedItems[0] : null;
                if (!Equals(prevSel, _selectedItem))
                    RaisePropertyChanged(SelectedItemProperty, prevSel!, _selectedItem!);
            }
            finally
            {
                _updatingSelection = false;
            }
            if (removed.Count > 0 || added.Count > 0)
                RaiseSelectionChanged(removed, added);
        }

        internal void NotifyTreeItemIsSelectedChanged(TreeViewItem item, bool isSelected)
        {
            if (_updatingSelection) return;
            var data = TreeItemFromContainer(item) ?? item;
            var removed = new List<object?>();
            var added = new List<object?>();
            var prevSel = _selectedItem;
            _updatingSelection = true;
            try
            {
                var list = SelectedItems;
                if (isSelected)
                {
                    if (!SelectionMode.HasFlag(SelectionMode.Multiple))
                    {
                        for (int i = list.Count - 1; i >= 0; i--)
                        {
                            var existing = list[i];
                            if (!Equals(existing, data))
                            {
                                removed.Add(existing);
                                SetItemSelectedState(existing, false);
                                list.RemoveAt(i);
                            }
                        }
                    }
                    if (!list.Contains(data))
                    {
                        list.Add(data);
                        added.Add(data);
                    }
                }
                else
                {
                    if (list.Contains(data))
                    {
                        list.Remove(data);
                        removed.Add(data);
                    }
                }
                _selectedItem = list.Count > 0 ? list[0] : null;
            }
            finally
            {
                _updatingSelection = false;
            }
            if (!Equals(prevSel, _selectedItem))
                RaisePropertyChanged(SelectedItemProperty, prevSel!, _selectedItem!);
            if (removed.Count > 0 || added.Count > 0)
                RaiseSelectionChanged(removed, added);
        }

        private void RaiseSelectionChanged(IList removed, IList added)
        {
            var args = new SelectionChangedEventArgs(SelectingItemsControl.SelectionChangedEvent, removed, added)
            {
                Source = this,
            };
            RaiseEvent(args);
        }

        private void SetItemSelectedState(object? item, bool selected)
        {
            if (item is TreeViewItem tvi)
            {
                tvi.SetIsSelectedFromTree(selected);
                return;
            }
            if (item != null && TreeContainerFromItem(item) is TreeViewItem container)
                container.SetIsSelectedFromTree(selected);
        }

        public void SelectAll()
        {
            if (!SelectionMode.HasFlag(SelectionMode.Multiple))
                return;
            var added = new List<object?>();
            var prevSel = _selectedItem;
            _updatingSelection = true;
            try
            {
                var list = SelectedItems;
                foreach (var tvi in EnumerateVisibleTreeViewItems(this))
                {
                    var data = TreeItemFromContainer(tvi) ?? tvi;
                    if (!list.Contains(data))
                    {
                        list.Add(data);
                        added.Add(data);
                    }
                    tvi.SetIsSelectedFromTree(true);
                }
                _selectedItem = list.Count > 0 ? list[0] : null;
            }
            finally
            {
                _updatingSelection = false;
            }
            if (!Equals(prevSel, _selectedItem))
                RaisePropertyChanged(SelectedItemProperty, prevSel!, _selectedItem!);
            if (added.Count > 0)
                RaiseSelectionChanged(Array.Empty<object?>(), added);
        }

        public void UnselectAll()
        {
            var list = SelectedItems;
            if (list.Count == 0) return;
            var removed = new List<object?>();
            var prevSel = _selectedItem;
            _updatingSelection = true;
            try
            {
                foreach (var x in list)
                {
                    removed.Add(x);
                    SetItemSelectedState(x, false);
                }
                list.Clear();
                _selectedItem = null;
            }
            finally
            {
                _updatingSelection = false;
            }
            if (!Equals(prevSel, _selectedItem))
                RaisePropertyChanged(SelectedItemProperty, prevSel!, _selectedItem!);
            RaiseSelectionChanged(removed, Array.Empty<object?>());
        }

        public void ExpandSubTree(TreeViewItem item)
        {
            if (item == null) return;
            item.IsExpanded = true;
            foreach (var child in EnumerateDirectChildTreeViewItems(item))
                ExpandSubTree(child);
        }

        public void CollapseSubTree(TreeViewItem item)
        {
            if (item == null) return;
            item.IsExpanded = false;
            foreach (var child in EnumerateDirectChildTreeViewItems(item))
                CollapseSubTree(child);
        }

        public IEnumerable<Control> GetRealizedTreeContainers()
        {
            foreach (var tvi in EnumerateAllTreeViewItems(this))
                yield return tvi;
        }

        public Control? TreeContainerFromItem(object item)
        {
            if (item is TreeViewItem direct && IsDescendantContainer(this, direct))
                return direct;
            return FindContainerForItem(this, item);
        }

        private static bool IsDescendantContainer(ItemsControl parent, TreeViewItem target)
        {
            for (StyledElement? cur = target.Parent; cur != null; cur = cur.Parent)
                if (ReferenceEquals(cur, parent)) return true;
            for (Visual? cur = target.VisualParent; cur != null; cur = cur.VisualParent)
                if (ReferenceEquals(cur, parent)) return true;
            return false;
        }

        private static Control? FindContainerForItem(ItemsControl parent, object item)
        {
            var direct = parent.ContainerFromItem(item);
            if (direct != null) return direct;
            int count = parent.ItemCount;
            for (int i = 0; i < count; i++)
            {
                var child = parent.ContainerFromIndex(i) as TreeViewItem
                    ?? (i < parent.Items.Count ? parent.Items[i] as TreeViewItem : null);
                if (child == null) continue;
                if (ReferenceEquals(child, item)) return child;
                var nested = FindContainerForItem(child, item);
                if (nested != null) return nested;
            }
            return null;
        }

        public object? TreeItemFromContainer(Control container)
        {
            if (container == null) return null;
            var direct = ItemFromContainer(container);
            if (direct != null) return direct;
            for (Visual? cur = container.VisualParent; cur != null; cur = cur.VisualParent)
            {
                if (cur is ItemsControl ic)
                {
                    var found = ic.ItemFromContainer(container);
                    if (found != null) return found;
                }
            }
            return container is TreeViewItem ? container : null;
        }

        internal static IEnumerable<TreeViewItem> EnumerateDirectChildTreeViewItems(ItemsControl container)
        {
            int count = container.ItemCount;
            for (int i = 0; i < count; i++)
            {
                var tvi = container.ContainerFromIndex(i) as TreeViewItem
                    ?? (i < container.Items.Count ? container.Items[i] as TreeViewItem : null);
                if (tvi != null)
                    yield return tvi;
            }
        }

        internal static IEnumerable<TreeViewItem> EnumerateAllTreeViewItems(ItemsControl container)
        {
            foreach (var tvi in EnumerateDirectChildTreeViewItems(container))
            {
                yield return tvi;
                foreach (var desc in EnumerateAllTreeViewItems(tvi))
                    yield return desc;
            }
        }

        internal static IEnumerable<TreeViewItem> EnumerateVisibleTreeViewItems(ItemsControl container)
        {
            foreach (var tvi in EnumerateDirectChildTreeViewItems(container))
            {
                if (!tvi.IsVisible) continue;
                yield return tvi;
                if (tvi.IsExpanded)
                {
                    foreach (var desc in EnumerateVisibleTreeViewItems(tvi))
                        yield return desc;
                }
            }
        }

        protected internal override bool NeedsContainerOverride(object? item, int index, out object? recycleKey)
        {
            recycleKey = null;
            return item is not TreeViewItem;
        }

        protected internal override Control CreateContainerForItemOverride(object? item, int index, object? recycleKey)
            => new TreeViewItem();

        protected internal override void PrepareContainerForItemOverride(Control container, object? item, int index)
        {
            if (container is TreeViewItem tvi && !ReferenceEquals(tvi, item))
                tvi.Header = item;
            base.PrepareContainerForItemOverride(container, item, index);
        }

        protected internal override void ContainerForItemPreparedOverride(Control container, object? item, int index)
        {
            base.ContainerForItemPreparedOverride(container, item, index);
            if (container is TreeViewItem tvi && _selectedItems != null && _selectedItems.Contains(item ?? tvi))
                tvi.SetIsSelectedFromTree(true);
        }

        protected TreeViewItem? GetContainerFromEventSource(object? eventSource)
        {
            for (Visual? cur = eventSource as Visual; cur != null; cur = cur.VisualParent)
                if (cur is TreeViewItem tvi) return tvi;
            return null;
        }

        protected override void OnGotFocus(FocusChangedEventArgs e) => base.OnGotFocus(e);
        protected override void OnKeyDown(KeyEventArgs e) => base.OnKeyDown(e);
        protected virtual bool ShouldTriggerSelection(Visual selectable, PointerEventArgs eventArgs) => true;
        protected virtual bool ShouldTriggerSelection(Visual selectable, KeyEventArgs eventArgs) => e_is_select_key(eventArgs);
        private static bool e_is_select_key(KeyEventArgs e) => e.Key == Key.Space || e.Key == Key.Enter;
        protected void UpdateSelectionFromContainer(Control container, bool select = true, bool rangeModifier = false, bool toggleModifier = false, bool rightButton = false)
        {
            if (container is TreeViewItem tvi)
                tvi.IsSelected = toggleModifier ? !tvi.IsSelected : select;
        }
        public virtual bool UpdateSelectionFromEvent(Control container, RoutedEventArgs eventArgs) => false;
        protected bool UpdateSelectionFromEventSource(object? eventSource, bool select = true, bool rangeModifier = false, bool toggleModifier = false, bool rightButton = false)
        {
            var tvi = GetContainerFromEventSource(eventSource);
            if (tvi == null) return false;
            UpdateSelectionFromContainer(tvi, select, rangeModifier, toggleModifier, rightButton);
            return true;
        }
        global::System.ValueTuple<bool, global::Avalonia.Input.IInputElement> ICustomKeyboardNavigation.GetNext(IInputElement element, NavigationDirection direction) => (false, default!);
    }

    public partial class TreeViewItem
    {
        private Control? _headerControl;
        private int _level;

        static TreeViewItem()
        {
            RequestBringIntoViewEvent.AddClassHandler<TreeViewItem>((x, e) => x.OnRequestBringIntoView(e));
        }

        public TreeViewItem() { }

        public bool IsExpanded
        {
            get => GetValue(IsExpandedProperty);
            set => SetValue(IsExpandedProperty, value);
        }

        public bool IsSelected
        {
            get => GetValue(IsSelectedProperty);
            set => SetValue(IsSelectedProperty, value);
        }

        public int Level
        {
            get => _level;
            private set
            {
                if (_level == value) return;
                var old = _level;
                _level = value;
                RaisePropertyChanged(LevelProperty, old, value);
            }
        }

        public event EventHandler<RoutedEventArgs>? Collapsed
        {
            add => AddHandler(CollapsedEvent, value);
            remove => RemoveHandler(CollapsedEvent, value);
        }

        public event EventHandler<RoutedEventArgs>? Expanded
        {
            add => AddHandler(ExpandedEvent, value);
            remove => RemoveHandler(ExpandedEvent, value);
        }

        internal void SetIsSelectedFromTree(bool value)
        {
            if (IsSelected != value)
                SetCurrentValue(IsSelectedProperty, value);
        }

        private TreeView? FindOwningTreeView()
        {
            for (StyledElement? cur = Parent; cur != null; cur = cur.Parent)
                if (cur is TreeView tv) return tv;
            for (Visual? cur = VisualParent; cur != null; cur = cur.VisualParent)
                if (cur is TreeView tv) return tv;
            return null;
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == IsExpandedProperty)
            {
                bool expanded = change.GetNewValue<bool>();
                RaiseEvent(new RoutedEventArgs(expanded ? ExpandedEvent : CollapsedEvent, this));
            }
            else if (change.Property == IsSelectedProperty)
            {
                bool selected = change.GetNewValue<bool>();
                PseudoClasses.Set(":selected", selected);
                FindOwningTreeView()?.NotifyTreeItemIsSelectedChanged(this, selected);
            }
        }

        protected override void OnApplyTemplate(TemplateAppliedEventArgs e)
        {
            base.OnApplyTemplate(e);
            _headerControl = e.NameScope.Find<Control>("PART_Header")
                ?? e.NameScope.Find<Control>("PART_HeaderPresenter");
        }

        protected override void OnAttachedToLogicalTree(LogicalTreeAttachmentEventArgs e)
        {
            base.OnAttachedToLogicalTree(e);
            int level = 0;
            for (StyledElement? cur = Parent; cur != null; cur = cur.Parent)
                if (cur is TreeViewItem) level++;
            Level = level;
        }

        protected internal override bool NeedsContainerOverride(object? item, int index, out object? recycleKey)
        {
            recycleKey = null;
            return item is not TreeViewItem;
        }

        protected internal override Control CreateContainerForItemOverride(object? item, int index, object? recycleKey)
            => new TreeViewItem();

        protected internal override void PrepareContainerForItemOverride(Control container, object? item, int index)
        {
            if (container is TreeViewItem tvi && !ReferenceEquals(tvi, item))
                tvi.Header = item;
            base.PrepareContainerForItemOverride(container, item, index);
        }

        protected internal override void ContainerForItemPreparedOverride(Control container, object? item, int index)
            => base.ContainerForItemPreparedOverride(container, item, index);

        protected virtual void OnHeaderDoubleTapped(TappedEventArgs e) { }
        protected override void OnKeyDown(KeyEventArgs e) => base.OnKeyDown(e);
        protected override void OnPointerPressed(PointerPressedEventArgs e) => base.OnPointerPressed(e);
        protected override void OnPointerReleased(PointerReleasedEventArgs e) => base.OnPointerReleased(e);

        protected virtual void OnRequestBringIntoView(RequestBringIntoViewEventArgs e)
        {
            if (ReferenceEquals(e.TargetObject, this) && _headerControl != null)
            {
                e.TargetObject = _headerControl;
                e.TargetRect = new Rect(_headerControl.Bounds.Size);
            }
        }
    }
}
