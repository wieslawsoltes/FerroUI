#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.Specialized;
using Avalonia.Controls;
using Avalonia.Controls.Presenters;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.VisualTree;

namespace Avalonia.Controls.Presenters
{
    public partial class ItemsPresenter
    {
        private Panel? _panel;
        private ItemsControl? _owner;
        private ItemsSourceView? _boundView;
        private bool _templateApplied;

        public Panel? Panel => _panel;

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == TemplatedParentProperty)
            {
                if (_owner != null && ReferenceEquals(_owner.Presenter, this))
                    _owner.SetPresenterInternal(null);
                _owner = change.NewValue as ItemsControl;
                if (_owner != null)
                {
                    _owner.SetPresenterInternal(this);
                    if (_panel != null)
                        SyncItemsToPanel();
                }
            }
            else if (change.Property == ItemsPanelProperty)
            {
                _templateApplied = false;
                if (_panel != null)
                    RebuildPanel();
            }
        }

        protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnAttachedToVisualTree(e);
            if (!_templateApplied)
                ApplyTemplate();
        }

        public sealed override void ApplyTemplate()
        {
            if (_templateApplied && _panel != null)
                return;
            _templateApplied = true;
            RebuildPanel();
        }

        internal void NotifyOwnerItemsChanged()
        {
            if (_panel != null)
                SyncItemsToPanel();
        }

        private void RebuildPanel()
        {
            if (_boundView != null)
            {
                _boundView.CollectionChanged -= OnSourceCollectionChanged;
                _boundView = null;
            }
            if (_panel != null)
            {
                if (_panel is VirtualizingPanel oldVp && oldVp.UsesCustomVirtualization)
                    oldVp.Detach();
                else
                {
                    if (_owner != null)
                    {
                        foreach (var c in _panel.Children)
                            if (c.Parent == _owner) _owner.LogicalChildren.Remove(c);
                    }
                    _panel.Children.Clear();
                }
                VisualChildren.Remove(_panel);
                _panel = null;
            }

            var tpl = ItemsPanel ?? _owner?.ItemsPanel;
            Panel panel;
            if (tpl != null)
            {
                panel = tpl.Build() ?? new StackPanel();
            }
            else
            {
                panel = new StackPanel();
            }

            if (_owner != null && panel.TemplatedParent == null)
                panel.TemplatedParent = _owner;

            _panel = panel;
            VisualChildren.Add(panel);
            if (_owner != null && panel is VirtualizingPanel vp && vp.UsesCustomVirtualization)
                vp.Attach(_owner);
            SyncItemsToPanel();
            InvalidateMeasure();
        }

        private void SyncItemsToPanel()
        {
            if (_panel == null) return;
            if (_boundView != null)
            {
                _boundView.CollectionChanged -= OnSourceCollectionChanged;
                _boundView = null;
            }

            var owner = _owner;
            if (owner == null)
            {
                _panel.Children.Clear();
                return;
            }

            var view = owner.ItemsView;
            _boundView = view;
            _boundView.CollectionChanged += OnSourceCollectionChanged;

            if (_panel is VirtualizingPanel vp && vp.UsesCustomVirtualization)
            {
                vp.Attach(owner);
                vp.RefreshItems(view, new NotifyCollectionChangedEventArgs(NotifyCollectionChangedAction.Reset));
                InvalidateMeasure();
                return;
            }

            foreach (var oldC in _panel.Children)
            {
                if (oldC.Parent == owner)
                    owner.LogicalChildren.Remove(oldC);
            }
            _panel.Children.Clear();
            for (int i = 0; i < view.Count; i++)
            {
                var container = CreateAndPrepareContainer(owner, view[i], i);
                _panel.Children.Add(container);
            }
            if (owner is SelectingItemsControl sic)
                sic.SyncContainerSelectionStatesInternal();
            InvalidateMeasure();
        }

        private Control CreateAndPrepareContainer(ItemsControl owner, object? item, int index)
        {
            Control container;
            if (owner.NeedsContainerOverride(item, index, out var recycleKey))
            {
                container = owner.CreateContainerForItemOverride(item, index, recycleKey);
            }
            else if (item is Control ctrl)
            {
                container = ctrl;
            }
            else
            {
                container = new ContentPresenter { Content = item };
            }

            if (container is ContentControl cc && !ReferenceEquals(cc, item))
            {
                cc.Content = item;
                if (owner.ItemTemplate != null && cc.ContentTemplate == null)
                    cc.ContentTemplate = owner.ItemTemplate;
                if (owner.ItemContainerTheme != null && cc.Theme == null)
                    cc.Theme = owner.ItemContainerTheme;
            }
            else if (container is ContentPresenter cp && !ReferenceEquals(cp, item))
            {
                cp.Content = item;
                if (owner.ItemTemplate != null && cp.ContentTemplate == null)
                    cp.ContentTemplate = owner.ItemTemplate;
            }

            if (container.Parent == null && !owner.LogicalChildren.Contains(container))
                owner.LogicalChildren.Add(container);

            owner.PrepareContainerForItemOverride(container, item, index);
            owner.ContainerForItemPreparedOverride(container, item, index);
            return container;
        }

        private void OnSourceCollectionChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            if (_panel == null || _owner == null) return;
            if (_panel is VirtualizingPanel vp && vp.UsesCustomVirtualization)
            {
                vp.RefreshItems(_owner.ItemsView, e);
                InvalidateMeasure();
                return;
            }
            var children = _panel.Children;
            switch (e.Action)
            {
                case NotifyCollectionChangedAction.Add:
                {
                    if (e.NewItems == null) break;
                    int idx = e.NewStartingIndex >= 0 ? Math.Min(e.NewStartingIndex, children.Count) : children.Count;
                    for (int i = 0; i < e.NewItems.Count; i++)
                    {
                        var container = CreateAndPrepareContainer(_owner, e.NewItems[i], idx + i);
                        children.Insert(idx + i, container);
                    }
                    break;
                }
                case NotifyCollectionChangedAction.Remove:
                {
                    if (e.OldItems == null || e.OldStartingIndex < 0) { SyncItemsToPanel(); break; }
                    int count = Math.Min(e.OldItems.Count, Math.Max(0, children.Count - e.OldStartingIndex));
                    for (int i = 0; i < count; i++)
                    {
                        var c = children[e.OldStartingIndex];
                        children.RemoveAt(e.OldStartingIndex);
                        if (c.Parent == _owner) _owner.LogicalChildren.Remove(c);
                        _owner.ClearContainerForItemOverride(c);
                    }
                    break;
                }
                case NotifyCollectionChangedAction.Move:
                {
                    if (e.OldStartingIndex < 0 || e.NewStartingIndex < 0) { SyncItemsToPanel(); break; }
                    int count = e.OldItems?.Count ?? 1;
                    var moved = new List<Control>(count);
                    for (int i = 0; i < count && e.OldStartingIndex < children.Count; i++)
                    {
                        moved.Add(children[e.OldStartingIndex]);
                        children.RemoveAt(e.OldStartingIndex);
                    }
                    int dst = Math.Clamp(e.NewStartingIndex, 0, children.Count);
                    for (int i = 0; i < moved.Count; i++)
                        children.Insert(dst + i, moved[i]);
                    break;
                }
                case NotifyCollectionChangedAction.Replace:
                {
                    if (e.NewItems == null || e.NewStartingIndex < 0) { SyncItemsToPanel(); break; }
                    for (int i = 0; i < e.NewItems.Count && e.NewStartingIndex + i < children.Count; i++)
                    {
                        var oldC = children[e.NewStartingIndex + i];
                        if (oldC.Parent == _owner) _owner.LogicalChildren.Remove(oldC);
                        _owner.ClearContainerForItemOverride(oldC);
                        children[e.NewStartingIndex + i] = CreateAndPrepareContainer(_owner, e.NewItems[i], e.NewStartingIndex + i);
                    }
                    break;
                }
                default:
                    SyncItemsToPanel();
                    break;
            }
            if (_owner is SelectingItemsControl sic)
                sic.SyncContainerSelectionStatesInternal();
            InvalidateMeasure();
        }
    }
}

namespace Avalonia.Controls
{
    public partial class ItemsControl
    {
        private ItemsPresenter? _presenter;
        private ItemsSourceView? _itemsView;
        private Generators.ItemContainerGenerator? _itemContainerGenerator;

        public ItemsPresenter? Presenter => _presenter;
        public Panel? ItemsPanelRoot => _presenter?.Panel;
        public Generators.ItemContainerGenerator ItemContainerGenerator
            => _itemContainerGenerator ??= new Generators.ItemContainerGenerator(this);

        public ItemsSourceView ItemsView
        {
            get
            {
                var src = ItemsSource ?? (IEnumerable?)Items;
                if (_itemsView == null || !ReferenceEquals(_itemsView.Source, src))
                    _itemsView = ItemsSourceView.GetOrCreate(src);
                return _itemsView;
            }
        }

        internal void SetPresenterInternal(ItemsPresenter? presenter)
        {
            _presenter = presenter;
        }

        internal void NotifyContainerIndexChanged(Control container, int oldIndex, int newIndex)
            => ContainerIndexChangedOverride(container, oldIndex, newIndex);

        protected internal virtual void ContainerForItemPreparedOverride(Control container, object? item, int index) { }
    }

    public partial class ListBoxItem
    {
        protected override void OnPointerPressed(PointerPressedEventArgs e)
        {
            base.OnPointerPressed(e);
            if (e.Handled) return;
            var props = e.GetCurrentPoint(this).Properties;
            if (e.Pointer.Type is PointerType.Pen or PointerType.Touch && !props.IsRightButtonPressed)
                return;
            var owner = SelectingItemsControl.ItemsControlFromItemContainer(this);
            if (owner != null)
                owner.UpdateSelectionFromEvent(this, e);
        }

        protected override void OnKeyDown(KeyEventArgs e)
        {
            base.OnKeyDown(e);
            if (e.Handled) return;
            if (e.Key == Key.Space || e.Key == Key.Enter)
            {
                var owner = SelectingItemsControl.ItemsControlFromItemContainer(this);
                if (owner != null)
                    owner.UpdateSelectionFromEvent(this, e);
            }
        }
    }
}

namespace Avalonia.Controls.Primitives
{
    public partial class SelectingItemsControl
    {
        internal void SyncContainerSelectionStatesInternal()
        {
            var sm = _selection;
            if (sm == null) return;
            var panel = ItemsPanelRoot;
            if (panel != null)
            {
                for (int i = 0; i < panel.Children.Count; i++)
                    SetIsSelected(panel.Children[i], sm.IsSelected(i));
            }
            else
            {
                for (int i = 0; i < VisualChildren.Count; i++)
                {
                    if (VisualChildren[i] is Control c)
                        SetIsSelected(c, sm.IsSelected(i));
                }
            }
        }

        public static SelectingItemsControl? ItemsControlFromItemContainer(Control container)
        {
            for (Visual? cur = container?.VisualParent; cur != null; cur = cur.VisualParent)
            {
                if (cur is SelectingItemsControl sic) return sic;
            }
            return null;
        }

        protected Control? GetContainerFromEventSource(object? eventSource)
        {
            for (Visual? cur = eventSource as Visual; cur != null; cur = cur.VisualParent)
            {
                if (ReferenceEquals(cur, this)) return null;
                if (cur is Control c && IndexFromContainer(c) >= 0)
                    return c;
            }
            return null;
        }

        protected void UpdateSelection(
            int index,
            bool select = true,
            bool rangeModifier = false,
            bool toggleModifier = false,
            bool rightButton = false,
            bool fromFocus = false)
        {
            if (index < 0 || index >= ItemsView.Count) return;

            var mode = SelectionMode;
            bool multi = mode.HasFlag(SelectionMode.Multiple);
            bool toggle = mode.HasFlag(SelectionMode.Toggle) || toggleModifier;
            bool always = mode.HasFlag(SelectionMode.AlwaysSelected);

            if (rightButton)
            {
                if (Selection.IsSelected(index))
                    return;
                rangeModifier = false;
                toggle = false;
            }

            Selection.BeginBatchUpdate();
            try
            {
                if (multi && rangeModifier)
                {
                    int anchor = Selection.AnchorIndex >= 0 ? Selection.AnchorIndex : 0;
                    if (!toggleModifier) Selection.Clear();
                    Selection.SelectRange(anchor, index);
                    Selection.AnchorIndex = anchor;
                }
                else if (multi && toggle)
                {
                    if (Selection.IsSelected(index))
                    {
                        if (!always || Selection.Count > 1)
                            Selection.Deselect(index);
                    }
                    else
                    {
                        Selection.Select(index);
                    }
                }
                else if (!multi && toggle)
                {
                    if (Selection.IsSelected(index))
                    {
                        if (!always) Selection.Clear();
                    }
                    else
                    {
                        Selection.SelectedIndex = index;
                    }
                }
                else if (select)
                {
                    Selection.SelectedIndex = index;
                }
            }
            finally
            {
                Selection.EndBatchUpdate();
            }
            SyncContainerSelectionStatesInternal();
        }

        protected void UpdateSelection(
            Control container,
            bool select = true,
            bool rangeModifier = false,
            bool toggleModifier = false,
            bool rightButton = false,
            bool fromFocus = false)
        {
            int idx = IndexFromContainer(container);
            if (idx >= 0)
                UpdateSelection(idx, select, rangeModifier, toggleModifier, rightButton, fromFocus);
        }

        public virtual bool UpdateSelectionFromEvent(Control container, RoutedEventArgs eventArgs)
        {
            if (container == null || eventArgs == null) return false;
            int idx = IndexFromContainer(container);
            if (idx < 0) return false;

            if (eventArgs is PointerEventArgs pe)
            {
                var mods = pe.KeyModifiers;
                bool range = mods.HasFlag(KeyModifiers.Shift);
                bool toggle = mods.HasFlag(KeyModifiers.Control);
                bool right = pe.GetCurrentPoint(container).Properties.IsRightButtonPressed;
                UpdateSelection(idx, true, range, toggle, right, false);
                eventArgs.Handled = true;
                return true;
            }
            if (eventArgs is KeyEventArgs ke)
            {
                var mods = ke.KeyModifiers;
                bool range = mods.HasFlag(KeyModifiers.Shift);
                bool toggle = mods.HasFlag(KeyModifiers.Control);
                UpdateSelection(idx, true, range, toggle, false, false);
                eventArgs.Handled = true;
                return true;
            }
            return false;
        }

        private int GetFocusedContainerIndex()
        {
            var panel = ItemsPanelRoot;
            if (panel != null)
            {
                for (int i = 0; i < panel.Children.Count; i++)
                {
                    var child = panel.Children[i];
                    if (child.IsFocused || child.IsKeyboardFocusWithin)
                        return IndexFromContainer(child);
                }
            }
            return -1;
        }

        protected bool MoveSelection(NavigationDirection direction, bool wrap = false, bool rangeModifier = false)
        {
            int count = ItemsView.Count;
            if (count == 0) return false;
            int focusedIdx = GetFocusedContainerIndex();
            int cur = focusedIdx >= 0 ? focusedIdx : (Selection.AnchorIndex >= 0 ? Selection.AnchorIndex : SelectedIndex);
            int next = direction switch
            {
                NavigationDirection.Next or NavigationDirection.Down or NavigationDirection.Right
                    => cur < 0 ? 0 : (cur + 1 < count ? cur + 1 : (wrap ? 0 : cur)),
                NavigationDirection.Previous or NavigationDirection.Up or NavigationDirection.Left
                    => cur < 0 ? count - 1 : (cur - 1 >= 0 ? cur - 1 : (wrap ? count - 1 : cur)),
                NavigationDirection.First => 0,
                NavigationDirection.Last => count - 1,
                _ => cur,
            };
            if (next < 0 || next >= count) return false;
            UpdateSelection(next, select: true, rangeModifier: rangeModifier);
            ContainerFromIndex(next)?.Focus(NavigationMethod.Directional);
            return true;
        }

        protected override void OnKeyDown(KeyEventArgs e)
        {
            base.OnKeyDown(e);
            if (e.Handled) return;
            NavigationDirection? dir = e.Key switch
            {
                Key.Down => NavigationDirection.Down,
                Key.Up => NavigationDirection.Up,
                Key.Left => NavigationDirection.Left,
                Key.Right => NavigationDirection.Right,
                Key.Home => NavigationDirection.First,
                Key.End => NavigationDirection.Last,
                _ => null,
            };
            if (dir.HasValue)
            {
                bool shift = e.KeyModifiers.HasFlag(KeyModifiers.Shift);
                bool ctrl = e.KeyModifiers.HasFlag(KeyModifiers.Control);
                if (ctrl && !shift)
                {
                    int count = ItemsView.Count;
                    if (count > 0)
                    {
                        int focusedIdx = GetFocusedContainerIndex();
                        int cur = focusedIdx >= 0 ? focusedIdx : (Selection.AnchorIndex >= 0 ? Selection.AnchorIndex : SelectedIndex);
                        int next = dir.Value switch
                        {
                            NavigationDirection.Next or NavigationDirection.Down or NavigationDirection.Right
                                => cur < 0 ? 0 : (cur + 1 < count ? cur + 1 : (WrapSelection ? 0 : cur)),
                            NavigationDirection.Previous or NavigationDirection.Up or NavigationDirection.Left
                                => cur < 0 ? count - 1 : (cur - 1 >= 0 ? cur - 1 : (WrapSelection ? count - 1 : cur)),
                            NavigationDirection.First => 0,
                            NavigationDirection.Last => count - 1,
                            _ => cur,
                        };
                        if (next >= 0 && next < count)
                        {
                            ContainerFromIndex(next)?.Focus(NavigationMethod.Directional);
                            e.Handled = true;
                        }
                    }
                    return;
                }
                if (MoveSelection(dir.Value, WrapSelection, shift))
                    e.Handled = true;
            }
        }
    }
}
