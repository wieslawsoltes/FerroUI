#nullable enable
// The automation peers are those of FerroUI (managed_automation.rs), and one of .NET stands in front of each. The platform asks FerroUI, which asks a class
// of an application for its members and patterns (`Answered`); what such a class does not override, and calls of its base, FerroUI answers (`Core`).
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Selection;
using Avalonia.Reactive;

namespace Avalonia.Automation.Peers
{
    public abstract unsafe partial class AutomationPeer
    {
        /// <summary>The peer FerroUI has already for the next object.</summary>
        [ThreadStatic] private static ulong s_taken;

        /// <summary>The children FerroUI got last, which it knows weakly.</summary>
        private protected IReadOnlyList<AutomationPeer>? _children;
        private EventHandler<AutomationPropertyChangedEventArgs>? _propertyChanged;
        private bool _isListening;

        /// <summary>FerroUI knows what to ask before the first control.</summary>
        internal static void Start() => FerroImports.PeerHost(&AnsweredCalled, &ChangedCalled);

        protected AutomationPeer() : this(null) { }

        private protected AutomationPeer(Control? owner)
        {
            (FerroHandle, s_taken) = (s_taken, 0);
            if (FerroHandle == 0) FerroHandle = FerroImports.PeerNew((int)Kind, owner?.FerroHandle ?? 0);
            var weak = FerroWeak.For(this);
            FerroElements.Add(GCHandle.ToIntPtr(weak), FerroHandle, 0);
            FerroElementBridge.Attach(FerroHandle, weak, IsOfApplication ? FerroHooks.Peer : 0);
        }

        internal ulong FerroHandle { get; }
        private protected bool IsOfApplication => FerroClasses.IsOwn?.Invoke(GetType()) != true;

        /// <summary>The peer of a handle, which it takes over: the one .NET has, that of its control, or one that is of no control.</summary>
        internal static AutomationPeer? Take(ulong handle)
        {
            if (handle == 0) return null;
            if (FerroElementBridge.ObjectOf(FerroNative.Api->ManagedData(handle)) is AutomationPeer known)
            {
                FerroElementBridge.Release(handle);
                return known;
            }
            var control = FerroObjects.Take<Control>(FerroImports.PeerOwner(handle));
            s_taken = handle;
            try { return control is { } owner && owner.GetAutomationPeer() is null ? owner.MakeAutomationPeer() : new FerroAutomationPeer(); }
            finally { s_taken = 0; }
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
            return value.Kind switch
            {
                0 => value,
                1 => throw new ElementNotEnabledException(TextOf(value)!),
                2 => throw new ArgumentOutOfRangeException(TextOf(value)),
                3 => throw new NotSupportedException(TextOf(value)),
                _ => throw new InvalidOperationException(TextOf(value)),
            };
        }

        /// <summary>A peer has the patterns its class has, but for one that FerroUI refuses now: a menu item without a menu does not expand.</summary>
        protected virtual object? GetProviderCore(Type providerType)
            => providerType.IsInstanceOfType(this) && !(Array.IndexOf(s_patterns, providerType) is >= 0 and var pattern && FerroImports.PeerRefuses(FerroHandle, pattern)) ? this : null;

        private T Pattern<T>() where T : class => (T)GetProviderCore(typeof(T))!;

        public event EventHandler<AutomationPropertyChangedEventArgs>? PropertyChanged
        {
            add
            {
                if (!_isListening) FerroCalls.PeerListen(FerroHandle);
                _isListening = true;
                _propertyChanged += value;
            }
            remove => _propertyChanged -= value;
        }

        public void RaisePropertyChangedEvent(AutomationProperty automationProperty, object? oldValue, object? newValue)
        {
            _propertyChanged?.Invoke(this, new(automationProperty, oldValue, newValue));
            int number = Array.IndexOf(s_properties, automationProperty);
            // No platform knows a property of an application.
            if (number < 0) return;
            var (before, after) = (OfAny(oldValue), OfAny(newValue));
            FerroCalls.PeerRaise(FerroHandle, number, &before, &after);
        }

        private static bool Answered(object asked, int member, PeerValue* value)
        {
            if (asked is Control control) value->Whole = (long)control.MakeAutomationPeer().FerroHandle;
            else if (asked is not AutomationPeer peer) return false;
            else if (member == (int)PeerMember.HasPattern) value->Whole = peer.GetProviderCore(s_patterns[value->Whole]) is null ? 0 : 1;
            else return peer.Answer((PeerMember)member, ref *value);
            return true;
        }

        /// <summary>FerroUI changed a property: what .NET raises it tells itself.</summary>
        private static void Changed(AutomationPeer peer, int property, PeerValue* before, PeerValue* after)
            => peer._propertyChanged?.Invoke(peer, new(s_properties[property], AnyOf(*before), AnyOf(*after)));
    }

    public partial class ControlAutomationPeer
    {
        public ControlAutomationPeer(Control owner) : base(owner ?? throw new ArgumentNullException(nameof(owner)))
        {
            Owner = owner;
            if (IsOfApplication) HearOwner();
        }

        public Control Owner { get; }

        /// <summary>Calls the members of an application that hear the control; FerroUI's own hear it there.</summary>
        private protected virtual void HearOwner() { }
    }

    public partial class SelectingItemsControlAutomationPeer
    {
        private protected override void HearOwner()
        {
            ISelectionModel? heard = null;
            Owner.PropertyChanged += OwnerPropertyChanged;
            // The one the control has, and each that takes its place.
            Owner.GetObservable(ListBox.SelectionProperty).Subscribe(selection =>
            {
                heard?.SelectionChanged -= OwnerSelectionChanged;
                (heard = selection)?.SelectionChanged += OwnerSelectionChanged;
            });
        }
    }
}
