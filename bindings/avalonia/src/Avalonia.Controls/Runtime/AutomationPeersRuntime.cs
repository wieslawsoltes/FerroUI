#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.CompilerServices;
using Avalonia.Automation.Provider;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Interactivity;
using Avalonia.VisualTree;
using FerroUI.Avalonia.Interop;
using FerroAbi = FerroUI.Abi.Avalonia_Controls.FerroAbi;

namespace Avalonia.Controls
{
    public partial class Control
    {
        internal global::Avalonia.Automation.Peers.AutomationPeer CreateAutomationPeerInternal()
            => OnCreateAutomationPeer() ?? new global::Avalonia.Automation.Peers.ControlAutomationPeer(this);

        protected virtual global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer()
            => new global::Avalonia.Automation.Peers.ControlAutomationPeer(this);
    }

}

namespace Avalonia.Automation
{
    public static partial class AutomationProperties
    {
        public static string? GetAcceleratorKey(StyledElement element) => element.GetValue(AcceleratorKeyProperty);
        public static void SetAcceleratorKey(StyledElement element, string? value) => element.SetValue(AcceleratorKeyProperty, value!);
        public static string? GetAccessKey(StyledElement element) => element.GetValue(AccessKeyProperty);
        public static void SetAccessKey(StyledElement element, string? value) => element.SetValue(AccessKeyProperty, value!);
        public static AccessibilityView GetAccessibilityView(StyledElement element) => element.GetValue(AccessibilityViewProperty);
        public static void SetAccessibilityView(StyledElement element, AccessibilityView value) => element.SetValue(AccessibilityViewProperty, value);
        public static string? GetAutomationId(StyledElement element) => element.GetValue(AutomationIdProperty);
        public static void SetAutomationId(StyledElement element, string? value) => element.SetValue(AutomationIdProperty, value!);
        public static string? GetClassNameOverride(StyledElement element) => element.GetValue(ClassNameOverrideProperty);
        public static void SetClassNameOverride(StyledElement element, string? value) => element.SetValue(ClassNameOverrideProperty, value!);
        public static Peers.AutomationControlType? GetControlTypeOverride(StyledElement element) => element.GetValue(ControlTypeOverrideProperty);
        public static void SetControlTypeOverride(StyledElement element, Peers.AutomationControlType? value) => element.SetValue(ControlTypeOverrideProperty, value);
        public static int GetHeadingLevel(StyledElement element) => element.GetValue(HeadingLevelProperty);
        public static void SetHeadingLevel(StyledElement element, int value) => element.SetValue(HeadingLevelProperty, value);
        public static string? GetHelpText(StyledElement element) => element.GetValue(HelpTextProperty);
        public static void SetHelpText(StyledElement element, string? value) => element.SetValue(HelpTextProperty, value!);
        public static bool GetIsColumnHeader(StyledElement element) => element.GetValue(IsColumnHeaderProperty);
        public static void SetIsColumnHeader(StyledElement element, bool value) => element.SetValue(IsColumnHeaderProperty, value);
        public static bool? GetIsControlElementOverride(StyledElement element) => element.GetValue(IsControlElementOverrideProperty);
        public static void SetIsControlElementOverride(StyledElement element, bool? value) => element.SetValue(IsControlElementOverrideProperty, value);
        public static IsOffscreenBehavior GetIsOffscreenBehavior(StyledElement element) => element.GetValue(IsOffscreenBehaviorProperty);
        public static void SetIsOffscreenBehavior(StyledElement element, IsOffscreenBehavior value) => element.SetValue(IsOffscreenBehaviorProperty, value);
        public static bool GetIsRequiredForForm(StyledElement element) => element.GetValue(IsRequiredForFormProperty);
        public static void SetIsRequiredForForm(StyledElement element, bool value) => element.SetValue(IsRequiredForFormProperty, value);
        public static bool GetIsRowHeader(StyledElement element) => element.GetValue(IsRowHeaderProperty);
        public static void SetIsRowHeader(StyledElement element, bool value) => element.SetValue(IsRowHeaderProperty, value);
        public static string? GetItemStatus(StyledElement element) => element.GetValue(ItemStatusProperty);
        public static void SetItemStatus(StyledElement element, string? value) => element.SetValue(ItemStatusProperty, value!);
        public static string? GetItemType(StyledElement element) => element.GetValue(ItemTypeProperty);
        public static void SetItemType(StyledElement element, string? value) => element.SetValue(ItemTypeProperty, value!);
        public static Control? GetLabeledBy(StyledElement element) => element.GetValue(LabeledByProperty);
        public static void SetLabeledBy(StyledElement element, Control? value) => element.SetValue(LabeledByProperty, value!);
        public static Peers.AutomationLandmarkType? GetLandmarkType(StyledElement element) => element.GetValue(LandmarkTypeProperty);
        public static void SetLandmarkType(StyledElement element, Peers.AutomationLandmarkType? value) => element.SetValue(LandmarkTypeProperty, value);
        public static AutomationLiveSetting GetLiveSetting(StyledElement element) => element.GetValue(LiveSettingProperty);
        public static void SetLiveSetting(StyledElement element, AutomationLiveSetting value) => element.SetValue(LiveSettingProperty, value);
        public static string? GetName(StyledElement element) => element.GetValue(NameProperty);
        public static void SetName(StyledElement element, string? value) => element.SetValue(NameProperty, value!);
        public static int GetPositionInSet(StyledElement element) => element.GetValue(PositionInSetProperty);
        public static void SetPositionInSet(StyledElement element, int value) => element.SetValue(PositionInSetProperty, value);
        public static int GetSizeOfSet(StyledElement element) => element.GetValue(SizeOfSetProperty);
        public static void SetSizeOfSet(StyledElement element, int value) => element.SetValue(SizeOfSetProperty, value);
    }
}

namespace Avalonia.Automation.Peers
{
    public partial class CalendarAutomationPeer
    {
        public CalendarAutomationPeer(Calendar owner) : base(owner) { }
        public IReadOnlyList<AutomationPeer> GetSelection() => Array.Empty<AutomationPeer>();
    }

    public unsafe partial class ControlAutomationPeer
    {
        private FerroOwned? _ferro;

        /// <summary>The peer FerroUI has for the control.</summary>
        internal ulong FerroHandle => (_ferro ??= MakeFerro()).Handle;

        private FerroOwned MakeFerro()
        {
            ulong peer;
            FerroAbi.Check(FerroAbi.ferro_control_automation_peer_create_peer_for_element(_owner.FerroHandle, &peer));
            return new(peer);
        }

        private static readonly ConditionalWeakTable<Control, AutomationPeer> s_peers = new();
        private readonly Control _owner = null!;
        private AutomationPeer? _parent;

        public ControlAutomationPeer(Control owner)
        {
            _owner = owner ?? throw new ArgumentNullException(nameof(owner));
        }

        protected internal ControlAutomationPeer() { }

        public Control Owner => _owner;

        public static AutomationPeer CreatePeerForElement(Control element)
        {
            if (element == null) throw new ArgumentNullException(nameof(element));
            if (s_peers.TryGetValue(element, out var existing))
                return existing;
            var created = element.CreateAutomationPeerInternal();
            s_peers.AddOrUpdate(element, created);
            return created;
        }

        public static AutomationPeer? FromElement(Control element)
        {
            if (element == null) throw new ArgumentNullException(nameof(element));
            return s_peers.TryGetValue(element, out var existing) ? existing : null;
        }

        public AutomationPeer GetOrCreate(Control element) => CreatePeerForElement(element);

        protected override AutomationControlType GetControlTypeOverrideCore()
            => AutomationProperties.GetControlTypeOverride(_owner) ?? GetAutomationControlTypeCore();
        protected override string? GetAutomationIdCore()
            => AutomationProperties.GetAutomationId(_owner) ?? _owner.Name;
        protected override Rect GetBoundingRectangleCore() => _owner.Bounds;
        protected override string GetClassNameOverrideCore()
            => AutomationProperties.GetClassNameOverride(_owner) ?? GetClassNameCore();
        protected override string? GetHelpTextCore() => AutomationProperties.GetHelpText(_owner);
        protected override AutomationPeer? GetLabeledByCore()
            => AutomationProperties.GetLabeledBy(_owner) is { } lbl ? CreatePeerForElement(lbl) : null;

        protected override string? GetNameCore()
        {
            var name = AutomationProperties.GetName(_owner);
            if (!string.IsNullOrEmpty(name)) return name;
            var labeledBy = AutomationProperties.GetLabeledBy(_owner);
            if (labeledBy != null) return CreatePeerForElement(labeledBy).GetName();
            return null;
        }

        protected virtual IReadOnlyList<AutomationPeer> GetChildrenCore()
        {
            var result = new List<AutomationPeer>();
            CollectChildPeers(_owner, result);
            return result;
        }

        private static void CollectChildPeers(Visual parent, List<AutomationPeer> result)
        {
            var vc = parent.VisualChildren;
            for (int i = 0; i < vc.Count; i++)
            {
                var child = vc[i];
                if (!child.IsVisible)
                    continue;
                if (child is Control c)
                {
                    var peer = CreatePeerForElement(c);
                    if (peer is NoneAutomationPeer || !peer.IsControlElement())
                        CollectChildPeers(c, result);
                    else
                        result.Add(peer);
                }
                else
                {
                    CollectChildPeers(child, result);
                }
            }
        }

        protected override IReadOnlyList<AutomationPeer> GetOrCreateChildrenCore() => GetChildrenCore();

        protected override AutomationPeer? GetParentCore()
        {
            if (_parent != null) return _parent;
            for (var p = _owner.VisualParent; p != null; p = p.VisualParent)
            {
                if (p is Control c)
                {
                    var peer = CreatePeerForElement(c);
                    if (peer is not NoneAutomationPeer && peer.IsControlElement())
                        return peer;
                }
            }
            return null;
        }

        protected override bool IsContentElementOverrideCore()
        {
            var view = AutomationProperties.GetAccessibilityView(_owner);
            return view switch
            {
                AccessibilityView.Content => true,
                AccessibilityView.Control => false,
                AccessibilityView.Raw => false,
                _ => IsContentElementCore(),
            };
        }

        protected override bool IsControlElementOverrideCore()
        {
            if (AutomationProperties.GetIsControlElementOverride(_owner) is bool b)
                return b;
            var view = AutomationProperties.GetAccessibilityView(_owner);
            return view switch
            {
                AccessibilityView.Content or AccessibilityView.Control => true,
                AccessibilityView.Raw => false,
                _ => IsControlElementCore(),
            };
        }

        protected override bool ShowContextMenuCore() => false;
        protected internal override bool TrySetParent(AutomationPeer? parent) { _parent = parent; return true; }
    }

    public partial class MenuItemAutomationPeer
    {
        public MenuItemAutomationPeer(MenuItem owner) : base(owner) { }
        public ToggleState ToggleState => Owner.IsChecked ? ToggleState.On : ToggleState.Off;
        void IInvokeProvider.Invoke() => Owner.RaiseEvent(new RoutedEventArgs(MenuItem.ClickEvent, Owner));
        void IToggleProvider.Toggle() => Owner.SetCurrentValue(MenuItem.IsCheckedProperty, !Owner.IsChecked);
    }

    public partial class PopupAutomationPeer
    {
        public PopupAutomationPeer(Popup owner) : base(owner) { }
        public new Popup Owner => (Popup)base.Owner;
        protected override IReadOnlyList<AutomationPeer> GetChildrenCore() => base.GetChildrenCore();
    }

    public partial class SplitButtonAutomationPeer
    {
        public SplitButtonAutomationPeer(SplitButton owner) : base(owner)
        {
            owner.PropertyChanged += (_, e) =>
            {
                if (e.Property == SplitButton.FlyoutProperty)
                    HookFlyout(e.OldValue as FlyoutBase, e.NewValue as FlyoutBase);
            };
            HookFlyout(null, owner.Flyout);
        }

        private void HookFlyout(FlyoutBase? oldF, FlyoutBase? newF)
        {
            if (oldF != null) { oldF.Opened -= OnFlyoutOpened; oldF.Closed -= OnFlyoutClosed; }
            if (newF != null) { newF.Opened += OnFlyoutOpened; newF.Closed += OnFlyoutClosed; }
        }
        private void OnFlyoutOpened(object? s, EventArgs e)
            => RaisePropertyChangedEvent(ExpandCollapsePatternIdentifiers.ExpandCollapseStateProperty, ExpandCollapseState.Collapsed, ExpandCollapseState.Expanded);
        private void OnFlyoutClosed(object? s, EventArgs e)
            => RaisePropertyChangedEvent(ExpandCollapsePatternIdentifiers.ExpandCollapseStateProperty, ExpandCollapseState.Expanded, ExpandCollapseState.Collapsed);

        void IInvokeProvider.Invoke()
        {
            if (!IsEnabled()) throw new ElementNotEnabledException();
            Owner.RaiseEvent(new RoutedEventArgs(SplitButton.ClickEvent, Owner));
            var cmd = Owner.Command;
            if (cmd != null && cmd.CanExecute(Owner.CommandParameter))
                cmd.Execute(Owner.CommandParameter);
        }
    }

    public partial class TabbedPageAutomationPeer
    {
        protected override string? GetNameCore() => base.GetNameCore() ?? Owner.Header?.ToString();
        protected override string GetClassNameCore() => "TabbedPage";
    }

    public partial class ToggleSplitButtonAutomationPeer
    {
        public ToggleSplitButtonAutomationPeer(ToggleSplitButton owner) : base(owner) { }
        public ToggleState ToggleState => Owner.IsChecked ? ToggleState.On : ToggleState.Off;
    }

    public partial class TreeViewAutomationPeer
    {
        private IReadOnlyList<AutomationPeer> _lastVisibleSelection = Array.Empty<AutomationPeer>();

        public TreeViewAutomationPeer(TreeView owner) : base(owner)
        {
            _lastVisibleSelection = GetSelection();
            owner.AddHandler(SelectingItemsControl.SelectionChangedEvent, (_, e) =>
            {
                if (!ReferenceEquals(e.Source, owner)) return;
                _lastVisibleSelection = GetSelection();
                RaisePropertyChangedEvent(SelectionPatternIdentifiers.SelectionProperty, null, _lastVisibleSelection);
            }, handledEventsToo: true);
            owner.AddHandler(TreeViewItem.ExpandedEvent, (_, _) => RefreshVisibleSelection(), handledEventsToo: true);
            owner.AddHandler(TreeViewItem.CollapsedEvent, (_, _) => RefreshVisibleSelection(), handledEventsToo: true);
            owner.LayoutUpdated += (_, _) => RefreshVisibleSelection();
        }
        public new TreeView Owner => (TreeView)base.Owner;
        public bool CanSelectMultiple => Owner.SelectionMode.HasFlag(SelectionMode.Multiple);

        private void RefreshVisibleSelection()
        {
            var cur = GetSelection();
            if (cur.Count == _lastVisibleSelection.Count)
            {
                bool same = true;
                for (int i = 0; i < cur.Count; i++)
                {
                    if (!ReferenceEquals(cur[i], _lastVisibleSelection[i]))
                    {
                        same = false;
                        break;
                    }
                }
                if (same) return;
            }
            var prev = _lastVisibleSelection;
            _lastVisibleSelection = cur;
            RaisePropertyChangedEvent(SelectionPatternIdentifiers.SelectionProperty, prev, cur);
        }

        public IReadOnlyList<AutomationPeer> GetSelection()
        {
            var list = new List<AutomationPeer>();
            CollectSelectedTreeViewItems(Owner, list);
            return list;
        }

        private static void CollectSelectedTreeViewItems(ItemsControl container, List<AutomationPeer> result)
        {
            int count = container.ItemCount;
            for (int i = 0; i < count; i++)
            {
                var item = container.ContainerFromIndex(i) as TreeViewItem
                    ?? (i < container.Items.Count ? container.Items[i] as TreeViewItem : null);
                if (item == null || !item.IsVisible) continue;
                if (item.IsSelected)
                    result.Add(CreatePeerForElement(item));
                if (item.IsExpanded)
                    CollectSelectedTreeViewItems(item, result);
            }
        }
    }

    public partial class TreeViewItemAutomationPeer
    {
        private ExpandCollapseState _lastExpandState;

        public TreeViewItemAutomationPeer(TreeViewItem owner) : base(owner)
        {
            _lastExpandState = ExpandCollapseState;
            owner.PropertyChanged += (_, e) =>
            {
                if (e.Property == TreeViewItem.IsExpandedProperty || e.Property == ItemsControl.ItemCountProperty)
                    UpdateExpandCollapseState();
                else if (e.Property == TreeViewItem.IsSelectedProperty)
                    RaisePropertyChangedEvent(SelectionItemPatternIdentifiers.IsSelectedProperty, e.OldValue, e.NewValue);
            };
            owner.ItemsView.CollectionChanged += (_, _) => UpdateExpandCollapseState();
            owner.Items.CollectionChanged += (_, _) => UpdateExpandCollapseState();
        }

        private void UpdateExpandCollapseState()
        {
            var next = ExpandCollapseState;
            if (next == _lastExpandState) return;
            var prev = _lastExpandState;
            _lastExpandState = next;
            RaisePropertyChangedEvent(ExpandCollapsePatternIdentifiers.ExpandCollapseStateProperty, prev, next);
        }

        public ExpandCollapseState ExpandCollapseState
            => Owner.ItemCount == 0 ? ExpandCollapseState.LeafNode
             : (Owner.IsExpanded ? ExpandCollapseState.Expanded : ExpandCollapseState.Collapsed);
        public ISelectionProvider? SelectionContainer
        {
            get
            {
                for (Visual? cur = Owner.VisualParent; cur != null; cur = cur.VisualParent)
                {
                    if (cur is TreeView tv)
                        return CreatePeerForElement(tv).GetProvider<ISelectionProvider>();
                }
                return null;
            }
        }
        public void Expand()
        {
            if (!IsEnabled()) throw new ElementNotEnabledException();
            if (ExpandCollapseState == ExpandCollapseState.LeafNode) throw new InvalidOperationException("Cannot expand a leaf TreeViewItem.");
            Owner.SetCurrentValue(TreeViewItem.IsExpandedProperty, true);
        }
        public void Collapse()
        {
            if (!IsEnabled()) throw new ElementNotEnabledException();
            if (ExpandCollapseState == ExpandCollapseState.LeafNode) throw new InvalidOperationException("Cannot collapse a leaf TreeViewItem.");
            Owner.SetCurrentValue(TreeViewItem.IsExpandedProperty, false);
        }
        void ISelectionItemProvider.AddToSelection() => Select();
        void ISelectionItemProvider.RemoveFromSelection() { if (!IsEnabled()) throw new ElementNotEnabledException(); Owner.SetCurrentValue(TreeViewItem.IsSelectedProperty, false); }
    }

    public partial class WindowAutomationPeer
    {
        public WindowAutomationPeer(Window owner) : base(owner) { }
        protected override IReadOnlyList<AutomationPeer> GetChildrenCore() => base.GetChildrenCore();
    }
}

namespace Avalonia.Controls.Automation.Peers
{
    using global::Avalonia.Automation;
    using global::Avalonia.Automation.Peers;
    using global::Avalonia.Automation.Provider;

    public partial class LabelAutomationPeer
    {
        protected override string? GetNameCore() => base.GetNameCore() ?? (Owner is Label l ? l.Content?.ToString() : null);
    }
}
