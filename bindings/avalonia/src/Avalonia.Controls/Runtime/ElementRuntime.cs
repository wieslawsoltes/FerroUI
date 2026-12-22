#nullable enable
namespace Avalonia.Controls
{
    public partial class Control
    {
        /// <summary>What few controls have (<see cref="ElementExtra"/>).</summary>
        private sealed class ControlExtra
        {
            /// <summary>What templates of .NET built last as parts of the control: FerroUI alone has them in its tree. A calendar has seven titles of days.</summary>
            public Queue<Control>? Parts;
            public Templates.DataTemplates? DataTemplates;
            public Avalonia.Automation.Peers.AutomationPeer? AutomationPeer;
        }

        private ControlExtra? OfControl => _extra?.OfControl as ControlExtra;
        private ControlExtra MakeOfControl() => (ControlExtra)(Extra.OfControl ??= new ControlExtra());

        internal Avalonia.Automation.Peers.AutomationPeer? GetAutomationPeer() => OfControl?.AutomationPeer;
        internal Avalonia.Automation.Peers.AutomationPeer GetOrCreateAutomationPeer() => GetAutomationPeer() ?? Avalonia.Automation.Peers.ControlAutomationPeer.CreatePeerForElement(this);
        internal Avalonia.Automation.Peers.AutomationPeer MakeAutomationPeer() => MakeOfControl().AutomationPeer = OnCreateAutomationPeer();

        internal override ulong ElementCreatePeer() => MakeAutomationPeer().FerroHandle;

        static Control() => Templates.NativeContent.Start();

        /// <summary>Builds a part of the control, as an adorner or the panel of its items: FerroUI writes the data context of one.</summary>
        internal override ulong ElementBuildTemplate(object? template, long scope)
        {
            if ((template as Styling.ITemplate)?.Build() is not Control part) return 0;
            DataContextProperty.Report(part);
            var parts = MakeOfControl().Parts ??= new();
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

    public partial class WindowIcon : IFerroOwned
    {
        private readonly Media.Imaging.Bitmap _bitmap;
        private FerroOwned? _made;

        public WindowIcon(Media.Imaging.Bitmap bitmap) => _bitmap = bitmap;
        ulong IFerroOwned.FerroHandle => (_made ??= new(FerroImports.IconOf(_bitmap.FerroHandle))).Handle;
        public WindowIcon(string fileName) : this(new Media.Imaging.Bitmap(fileName)) { }
        public WindowIcon(System.IO.Stream stream) : this(new Media.Imaging.Bitmap(stream)) { }
        public void Save(System.IO.Stream stream) => _bitmap.Save(stream);
    }
}
