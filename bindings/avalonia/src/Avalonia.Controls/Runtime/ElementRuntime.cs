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
            if (_command != null || change.Property.PropertyType == typeof(ICommand)) OnCommandChanged(change);
        }

        /// <summary>Builds a part of the control, as an adorner: FerroUI writes the data context of one.</summary>
        internal override ulong ElementBuildTemplate(object? template, long scope)
        {
            if ((template as ITemplate<Control>)?.Build() is not { } part) return 0;
            DataContextProperty.Report(part);
            var parts = MakeOfControl().Parts ??= new();
            if (parts.Count == 8) parts.Dequeue();
            parts.Enqueue(part);
            return part.FerroHandle;
        }

        /// <summary>The command of a control that has one: FerroUI runs it, and asks whether it can run.</summary>
        private void OnCommandChanged(AvaloniaPropertyChangedEventArgs change)
        {
            if (this is not ICommandSource) return;
            if (change.Property.PropertyType == typeof(ICommand))
            {
                if (change.OldValue is ICommand before && _command is { } link) WeakEvents.CommandCanExecuteChanged.Unsubscribe(before, link);
                if (change.NewValue is ICommand now) WeakEvents.CommandCanExecuteChanged.Subscribe(now, _command = new CommandLink(this));
                else _command = null;
            }
            else if (change.Property.Name != nameof(ICommandSource.CommandParameter)) return;
            FerroElementBridge.SetCommand(FerroHandle, _command != null);
        }

        internal override bool ElementCommand(bool execute)
        {
            if (this is not ICommandSource { Command: { } command } source) return true;
            if (!execute) return command.CanExecute(source.CommandParameter);
            command.Execute(source.CommandParameter);
            return true;
        }

        /// <summary>Hears a command that lives longer than the control, which has this object.</summary>
        private sealed class CommandLink(Control control) : IWeakEventSubscriber<EventArgs>
        {
            void IWeakEventSubscriber<EventArgs>.OnEvent(object? sender, WeakEvent ev, EventArgs e)
            {
                if (control.CheckAccess()) FerroElementBridge.SetCommand(control.FerroHandle, control._command != null);
                else control.Dispatcher.Post(() => FerroElementBridge.SetCommand(control.FerroHandle, control._command != null));
            }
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
