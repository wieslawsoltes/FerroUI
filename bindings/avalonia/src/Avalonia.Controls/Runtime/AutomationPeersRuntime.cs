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
        protected override Rect GetBoundingRectangleCore() => _owner.Bounds;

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
    }

    public partial class MenuItemAutomationPeer
    {
        public MenuItemAutomationPeer(MenuItem owner) : base(owner) { }
        public ToggleState ToggleState => Owner.IsChecked ? ToggleState.On : ToggleState.Off;
        void IInvokeProvider.Invoke() => Owner.RaiseEvent(new RoutedEventArgs(MenuItem.ClickEvent, Owner));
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

}
