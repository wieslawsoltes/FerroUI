#nullable enable
// The automation peers are those of FerroUI (managed_automation.rs), and one of .NET stands in front of each. The platform asks FerroUI, which asks a class
// of an application for its members and patterns (`Answered`); what such a class does not override, and calls of its base, FerroUI answers (`Core`).
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Selection;

namespace Avalonia.Automation
{
    public partial class ElementNotEnabledException
    {
        public ElementNotEnabledException() : base("Element not enabled.") { }
    }
}

namespace Avalonia.Automation.Peers
{
    /// <summary>What crosses for a member of a peer. A handle FerroUI gives is taken over, one of .NET stays its own.</summary>
    internal unsafe partial struct FerroPeerValue
    {
        public PeerValue Crossed;

        public double X { readonly get => Crossed.X; set => Crossed.X = value; }
        public double Y { readonly get => Crossed.Y; set => Crossed.Y = value; }
        public long Whole { readonly get => Crossed.Whole; set => Crossed.Whole = value; }
        public bool Flag { readonly get => Whole != 0; set => Whole = value ? 1 : 0; }
        public AutomationPeer? Peer { readonly get => AutomationPeer.Take((ulong)Whole); set => Whole = (long)(value?.FerroHandle ?? 0); }

        public Rect Area
        {
            readonly get => new(X, Y, Crossed.Width, Crossed.Height);
            set => (X, Y, Crossed.Width, Crossed.Height) = (value.X, value.Y, value.Width, value.Height);
        }

        public string? Text
        {
            readonly get => Whole < 0 ? null : Encoding.UTF8.GetString((byte*)Crossed.Data, (int)Whole);
            set
            {
                Whole = -1;
                if (value is null) return;
                fixed (byte* text = FerroBound.Utf8(value, stackalloc byte[256], out long length))
                fixed (PeerValue* kept = &Crossed) FerroImports.PeerKeep(kept, text, (int)length, false);
            }
        }

        public IReadOnlyList<AutomationPeer>? Peers
        {
            readonly get => Whole < 0 ? null : Array.ConvertAll(new ReadOnlySpan<ulong>(Crossed.Data, (int)Whole).ToArray(), static handle => AutomationPeer.Take(handle)!);
            set
            {
                Whole = -1;
                if (value is null) return;
                fixed (ulong* peers = value.Select(static peer => peer.FerroHandle).ToArray())
                fixed (PeerValue* kept = &Crossed) FerroImports.PeerKeep(kept, peers, value.Count, true);
            }
        }
    }

    public abstract unsafe partial class AutomationPeer
    {
        /// <summary>The peer FerroUI has already for the next object.</summary>
        [ThreadStatic] private static ulong s_taken;

        /// <summary>The children FerroUI got last, which it knows weakly.</summary>
        private protected IReadOnlyList<AutomationPeer>? _children;
        private EventHandler<AutomationPropertyChangedEventArgs>? _propertyChanged;
        private AutomationPropertyChangedEventArgs? _raised;
        private bool _isListening;

        static AutomationPeer() => FerroImports.PeerHost(&Answered, &Changed);

        protected AutomationPeer() : this(null) { }

        private protected AutomationPeer(Control? owner)
        {
            (FerroHandle, s_taken) = (s_taken, 0);
            if (FerroHandle == 0) FerroHandle = FerroImports.PeerNew((int)Kind, owner?.FerroHandle ?? 0);
            var weak = FerroWeak.For(this);
            FerroElements.Add(GCHandle.ToIntPtr(weak), FerroHandle, 0);
            FerroElementBridge.Attach(FerroHandle, weak, IsOfApplication ? Hook : 0);
        }

        /// <summary>What a class of an application is called for. Who asks for it has FerroUI know what answers.</summary>
        internal static FerroHooks Hook => FerroHooks.Peer;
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

        /// <summary>Runs the member FerroUI has.</summary>
        internal FerroPeerValue Core(PeerMember member, FerroPeerValue value = default)
        {
            using (FerroElementBridge.Calling()) FerroNative.Check(FerroImports.PeerBase(FerroHandle, (int)member, &value.Crossed));
            return value.Crossed.Kind switch
            {
                0 => value,
                1 => throw new ElementNotEnabledException(value.Text!),
                2 => throw new ArgumentOutOfRangeException(value.Text),
                3 => throw new NotSupportedException(value.Text),
                _ => throw new InvalidOperationException(value.Text),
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
                if (!_isListening) FerroNative.Check(FerroImports.PeerListen(FerroHandle));
                _isListening = true;
                _propertyChanged += value;
            }
            remove => _propertyChanged -= value;
        }

        public void RaisePropertyChangedEvent(AutomationProperty automationProperty, object? oldValue, object? newValue)
        {
            var change = new AutomationPropertyChangedEventArgs(automationProperty, oldValue, newValue);
            int number = Array.IndexOf(s_properties, automationProperty);
            if (number < 0)
            {
                // A property of an application: no platform knows it.
                _propertyChanged?.Invoke(this, change);
                return;
            }
            var (before, after, outer) = (new FerroPeerValue { Any = oldValue }, new FerroPeerValue { Any = newValue }, _raised);
            _raised = change;
            try { using (FerroElementBridge.Calling()) FerroNative.Check(FerroImports.PeerRaise(FerroHandle, number, &before.Crossed, &after.Crossed)); }
            finally { _raised = outer; }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static byte Answered(void* data, int member, PeerValue* crossed)
        {
            try
            {
                ref var value = ref *(FerroPeerValue*)crossed;
                var asked = FerroElementBridge.ObjectOf(data);
                if (asked is Control control) value.Peer = control.MakeAutomationPeer();
                else if (asked is not AutomationPeer peer) return 0;
                else if (member == (int)PeerMember.HasPattern) value.Flag = peer.GetProviderCore(s_patterns[value.Whole]) is not null;
                else return peer.Answer((PeerMember)member, ref value) ? (byte)1 : (byte)0;
                return 1;
            }
            catch (Exception e)
            {
                FerroElementBridge.Failed(e);
                return 0;
            }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void Changed(void* data, int property, PeerValue* before, PeerValue* after)
        {
            try
            {
                if (FerroElementBridge.ObjectOf(data) is AutomationPeer { _propertyChanged: { } heard } peer)
                    heard(peer, peer._raised is { } raised && raised.Property == s_properties[property] ? raised : new(s_properties[property], ((FerroPeerValue*)before)->Any, ((FerroPeerValue*)after)->Any));
            }
            catch (Exception e) { FerroElementBridge.Failed(e); }
        }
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
            Owner.PropertyChanged += (_, e) => { if (e.Property == ListBox.SelectionProperty) HearSelection(e.OldValue as ISelectionModel, e.NewValue as ISelectionModel); };
            Owner.PropertyChanged += OwnerPropertyChanged;
            HearSelection(null, Owner.GetValue(ListBox.SelectionProperty));
        }

        private void HearSelection(ISelectionModel? before, ISelectionModel? after)
        {
            before?.SelectionChanged -= OwnerSelectionChanged;
            after?.SelectionChanged += OwnerSelectionChanged;
        }
    }
}
