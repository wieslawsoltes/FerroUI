#nullable enable
// The automation peers are those of FerroUI (managed_automation.rs), and one of .NET stands in front of each. The platform asks FerroUI, which asks a class
// of an application for its members and patterns (`Answer`); what such a class does not override, and calls of its base, FerroUI answers (`Core`).
using System.Runtime.InteropServices;
using System.Text;
using Avalonia.Controls;

namespace Avalonia.Automation.Peers
{
    public abstract unsafe partial class AutomationPeer
    {
        /// <summary>The children FerroUI got last, which it knows weakly.</summary>
        private protected IReadOnlyList<AutomationPeer>? _children;

        protected AutomationPeer() : this(null) { }

        private protected AutomationPeer(Control? owner)
        {
            var taken = FerroObjects.IsTaking ? FerroObjects.ForThis() : null;
            var weak = taken != null ? GCHandle.FromIntPtr((nint)taken->Record->Data) : FerroWeak.For(this);
            if (taken != null) (FerroHandle, weak.Target) = (taken->Handle, this);
            else
            {
                ulong peer;
                FerroElementBridge.Enter();
                int made = New(owner?.FerroHandle ?? 0, &peer);
                FerroElementBridge.Leave();
                FerroNative.Check(made);
                FerroElements.Add(GCHandle.ToIntPtr(weak), FerroHandle = peer);
            }
            if (taken == null || IsOfApplication) FerroElementBridge.Attach(FerroHandle, weak, IsOfApplication ? FerroHooks.Peer : 0);
        }

        internal ulong FerroHandle { get; }

        /// <summary>The peer of a handle, which it takes over: the one .NET has, that of its control, or one that is of no control.</summary>
        internal static AutomationPeer? Take(ulong handle)
        {
            if (handle == 0 || FerroElementBridge.ObjectOf(FerroNative.Api->ManagedData(handle)) != null) return FerroObjects.Take<AutomationPeer>(handle);
            var control = FerroObjects.Take<Control>(FerroImports.PeerOwner(handle));
            return FerroObjects.Take<AutomationPeer>(handle, control != null && control.GetAutomationPeer() is null ? control.MakeAutomationPeer : static () => new FerroAutomationPeer());
        }

        internal static string? TextOf(in PeerValue value) => value.Whole < 0 ? null : Encoding.UTF8.GetString((byte*)value.Data, (int)value.Whole);
        internal static PeerValue Of(string? text) => *FerroImports.PeerText(text);
        internal static Rect AreaOf(in PeerValue value) => new(value.X, value.Y, value.Width, value.Height);
        internal static PeerValue Of(Rect area) => new() { X = area.X, Y = area.Y, Width = area.Width, Height = area.Height };
        /// <summary>The peers of a value, which has a reference to each.</summary>
        internal static IReadOnlyList<AutomationPeer>? PeersOf(in PeerValue value)
            => value.Whole < 0 ? null : Array.ConvertAll(new ReadOnlySpan<ulong>(value.Data, (int)value.Whole).ToArray(), static handle => Take(handle)!);
        internal static PeerValue Of(IReadOnlyList<AutomationPeer>? peers)
            => peers is null ? new() { Whole = -1 } : *FerroImports.PeerList(peers.Select(static peer => peer.FerroHandle).ToArray());

        /// <summary>Runs the member FerroUI has.</summary>
        internal PeerValue Core(PeerMember member, PeerValue value = default)
        {
            FerroCalls.PeerBase(FerroHandle, (int)member, &value);
            return value.Kind == 0 ? value : throw Refused(value);
        }

        /// <summary>A peer has the patterns its class has, but for one that FerroUI refuses now: a menu item without a menu does not expand.</summary>
        protected virtual object? GetProviderCore(Type providerType)
            => providerType.IsInstanceOfType(this) && !FerroImports.PeerRefuses(FerroHandle, Array.IndexOf(s_patterns, providerType)) ? this : null;

        public void RaisePropertyChangedEvent(AutomationProperty property, object? oldValue, object? newValue)
        {
            PropertyChanged?.Invoke(this, new(property, oldValue, newValue));
            var (before, after) = (OfAny(oldValue), OfAny(newValue));
            FerroCalls.PeerRaise(FerroHandle, Array.IndexOf(s_properties, property), &before, &after);
        }

        /// <summary>FerroUI changed a property: what .NET raises it tells itself.</summary>
        private void Changed(int property, PeerValue* before, PeerValue* after) => PropertyChanged?.Invoke(this, new(s_properties[property], AnyOf(*before), AnyOf(*after)));
    }

    public partial class ControlAutomationPeer
    {
        public ControlAutomationPeer(Control owner) : base(owner ?? throw new ArgumentNullException(nameof(owner)))
        {
            Owner = owner;
            if (IsOfApplication) HearOwner();
        }

        public Control Owner { get; }
    }

    public partial class SelectingItemsControlAutomationPeer
    {
        private protected override void HearOwner()
        {
            Owner.PropertyChanged += OwnerPropertyChanged;
            Owner.GetValue(ListBox.SelectionProperty).SelectionChanged += OwnerSelectionChanged;
            Owner.PropertyChanged += (_, e) =>
            {
                if (e.Property != ListBox.SelectionProperty) return;
                if (e.OldValue is Controls.Selection.ISelectionModel before) before.SelectionChanged -= OwnerSelectionChanged;
                if (e.NewValue is Controls.Selection.ISelectionModel now) now.SelectionChanged += OwnerSelectionChanged;
            };
        }
    }
}
