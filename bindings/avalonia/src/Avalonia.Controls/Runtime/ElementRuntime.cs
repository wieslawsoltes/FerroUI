#nullable enable
using System.Windows.Input;
using Avalonia.Controls.Primitives;
using Avalonia.Utilities;

namespace Avalonia.Controls
{
    public partial class Control
    {
        /// <summary>What few controls have (<see cref="ElementExtra"/>).</summary>
        private sealed class ControlExtra
        {
            public CommandLink? Command;
            /// <summary>What templates of .NET built last as parts of the control: FerroUI alone has them in its tree. A calendar has seven titles of days.</summary>
            public Queue<Control>? Parts;
            public Templates.DataTemplates? DataTemplates;
            public Avalonia.Automation.Peers.AutomationPeer? AutomationPeer;
        }

        private ControlExtra? OfControl => _extra?.OfControl as ControlExtra;
        private ControlExtra MakeOfControl() => (ControlExtra)(Extra.OfControl ??= new ControlExtra());

        private CommandLink? _command { get => OfControl?.Command; set => MakeOfControl().Command = value; }

        internal Avalonia.Automation.Peers.AutomationPeer? GetAutomationPeer() => OfControl?.AutomationPeer;
        internal Avalonia.Automation.Peers.AutomationPeer GetOrCreateAutomationPeer() => GetAutomationPeer() ?? Avalonia.Automation.Peers.ControlAutomationPeer.CreatePeerForElement(this);
        internal Avalonia.Automation.Peers.AutomationPeer MakeAutomationPeer() => MakeOfControl().AutomationPeer = OnCreateAutomationPeer();

        static Control()
        {
            Templates.NativeContent.Start();
            Avalonia.Automation.Peers.AutomationPeer.Start();
        }

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if ((_command != null || change.Property.PropertyType == typeof(ICommand)) && this is ICommandSource)
            {
                var link = _command;
                CommandLink.Changed(this, ref link, change);
                _command = link;
            }
        }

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

        internal override bool ElementCommand(bool execute) => this is not ICommandSource source || CommandLink.Run(source.Command, source.CommandParameter, execute);
    }

    /// <summary>The command of an object that has one: FerroUI runs it, and asks whether it can run. The command lives longer than the object, which has this one.</summary>
    internal sealed class CommandLink(AvaloniaObject owner) : IWeakEventSubscriber<EventArgs>
    {
        internal static void Changed(AvaloniaObject owner, ref CommandLink? link, AvaloniaPropertyChangedEventArgs change)
        {
            if (change.Property.PropertyType == typeof(ICommand))
            {
                if (change.OldValue is ICommand before && link != null) WeakEvents.CommandCanExecuteChanged.Unsubscribe(before, link);
                link = change.NewValue is ICommand ? new CommandLink(owner) : null;
                if (change.NewValue is ICommand now) WeakEvents.CommandCanExecuteChanged.Subscribe(now, link!);
            }
            else if (link is null || change.Property.Name != nameof(ICommandSource.CommandParameter)) return;
            FerroElementBridge.SetCommand(owner.FerroHandle, link != null);
        }

        internal static bool Run(ICommand? command, object? parameter, bool execute)
        {
            if (!execute || command is null) return command is null || command.CanExecute(parameter);
            command.Execute(parameter);
            return true;
        }

        void IWeakEventSubscriber<EventArgs>.OnEvent(object? sender, WeakEvent ev, EventArgs e)
        {
            if (owner.CheckAccess()) FerroElementBridge.SetCommand(owner.FerroHandle, true);
            else owner.Dispatcher.Post(() => ((IWeakEventSubscriber<EventArgs>)this).OnEvent(sender, ev, e));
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
