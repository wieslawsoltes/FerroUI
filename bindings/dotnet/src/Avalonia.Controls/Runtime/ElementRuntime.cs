#nullable enable
using FerroAbi = FerroUI.Abi.Avalonia_Controls.FerroAbi;

namespace Avalonia.Controls
{
    public partial class Control
    {
        private Templates.DataTemplates? _dataTemplates { get => _extra?.DataTemplates as Templates.DataTemplates; set => Extra.DataTemplates = Templates.NativeContent.Tie(this, value!); }

        internal Avalonia.Automation.Peers.AutomationPeer? GetAutomationPeer() => _extra?.AutomationPeer as Avalonia.Automation.Peers.AutomationPeer;

        /// <summary>The one peer of the control, which FerroUI has or makes.</summary>
        internal unsafe Avalonia.Automation.Peers.AutomationPeer GetOrCreateAutomationPeer()
        {
            ulong peer;
            FerroAbi.Check(FerroAbi.ferro_control_automation_peer_create_peer_for_element(FerroHandle, &peer));
            return Avalonia.Automation.Peers.AutomationPeer.Take(peer)!;
        }

        internal Avalonia.Automation.Peers.AutomationPeer MakeAutomationPeer() => HasPeers ? (Avalonia.Automation.Peers.AutomationPeer)(Extra.AutomationPeer = OnCreateAutomationPeer()) : null!;

        /// <summary>Whether a class of the application may say which peer it has. A trimmed program in which no assembly names one has the switch off: FerroUI has the peers
        /// of its classes by itself (<c>FerroUIHasAutomationPeers</c>).</summary>
        [System.Diagnostics.CodeAnalysis.FeatureSwitchDefinition("FerroUI.Avalonia.HasAutomationPeers")]
        private static bool HasPeers => !AppContext.TryGetSwitch("FerroUI.Avalonia.HasAutomationPeers", out bool has) || has;

        static Control() { Templates.NativeContent.Start(); InputArgumentsOfControls.Give(); }

        /// <summary>Builds a part of the control, as an adorner or the panel of its items. FerroUI alone has it in its tree, so the last ones are kept here: a calendar has seven titles of days.</summary>
        internal override ulong ElementBuildTemplate(object? template, long scope)
        {
            if ((template as Styling.ITemplate)?.Build() is not Control part) return 0;
            var parts = (Queue<Control>)(Extra.Parts ??= new Queue<Control>(8));
            if (parts.Count == 8) parts.Dequeue();
            parts.Enqueue(part);
            return part.FerroHandle;
        }
    }
}
