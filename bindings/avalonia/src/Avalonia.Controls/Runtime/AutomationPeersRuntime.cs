#nullable enable
using FerroAbi = FerroUI.Abi.Avalonia_Controls.FerroAbi;

namespace Avalonia.Automation.Peers
{
    public unsafe partial class ControlAutomationPeer
    {
        private FerroOwned? _ferro;

        /// <summary>The peer FerroUI has for the control.</summary>
        internal ulong FerroHandle => (_ferro ??= MakeFerro()).Handle;

        private FerroOwned MakeFerro()
        {
            ulong peer;
            FerroAbi.Check(FerroAbi.ferro_control_automation_peer_create_peer_for_element(Owner.FerroHandle, &peer));
            return new(peer);
        }
    }
}
