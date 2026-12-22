#nullable enable
namespace Avalonia.Controls
{
    public partial class Control
    {
        private Templates.DataTemplates? _dataTemplates { get => _extra?.DataTemplates as Templates.DataTemplates; set => Extra.DataTemplates = Templates.NativeContent.Tie(this, value!); }

        internal Avalonia.Automation.Peers.AutomationPeer? GetAutomationPeer() => _extra?.AutomationPeer as Avalonia.Automation.Peers.AutomationPeer;
        internal Avalonia.Automation.Peers.AutomationPeer GetOrCreateAutomationPeer() => GetAutomationPeer() ?? Avalonia.Automation.Peers.ControlAutomationPeer.CreatePeerForElement(this);
        internal Avalonia.Automation.Peers.AutomationPeer MakeAutomationPeer() => (Avalonia.Automation.Peers.AutomationPeer)(Extra.AutomationPeer = OnCreateAutomationPeer());

        internal override ulong ElementCreatePeer() => MakeAutomationPeer().FerroHandle;

        static Control() => Templates.NativeContent.Start();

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

    /// <summary>FerroUI opens the menu where it belongs; <see cref="Open(Control)"/> does it from code.</summary>
    public partial class ContextMenu : Styling.ISetterValue
    {
        public void Open(Control? control) => FerroElementBridge.ShowFlyout(FerroHandle, control?.FerroHandle ?? 0, false);
    }
}
