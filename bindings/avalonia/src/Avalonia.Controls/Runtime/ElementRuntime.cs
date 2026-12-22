#nullable enable
using System.Windows.Input;
using Avalonia.Utilities;

namespace Avalonia.Controls
{
    public partial class Control
    {
        /// <summary>What few controls have (<see cref="ElementExtra"/>).</summary>
        private sealed class ControlExtra
        {
            public CommandLink? Command;
            public Dictionary<int, PartTemplate?>? PartTemplates;
            public Templates.DataTemplates? DataTemplates;
            public Avalonia.Automation.Peers.AutomationPeer? AutomationPeer;
        }

        private ControlExtra? OfControl => _extra?.OfControl as ControlExtra;
        private ControlExtra MakeOfControl() => (ControlExtra)(Extra.OfControl ??= new ControlExtra());

        private CommandLink? _command { get => OfControl?.Command; set => MakeOfControl().Command = value; }
        private Avalonia.Automation.Peers.AutomationPeer? _automationPeer { get => OfControl?.AutomationPeer; set => MakeOfControl().AutomationPeer = value; }

        static Control() => Templates.NativeContent.Start();

        private protected override FerroHooks OverriddenMembers() => base.OverriddenMembers() | OverriddenLoad() | (IsOfApplication((Action<SizeChangedEventArgs>)OnSizeChanged) ? FerroHooks.Bounds : 0);

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if ((_command != null || change.Property.PropertyType == typeof(ICommand)) && this is ICommandSource)
            {
                var link = _command;
                CommandLink.Changed(this, ref link, change);
                _command = link;
            }
            if (change.Property == FocusAdornerProperty) SetPartTemplate(3, FocusAdorner, 1);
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

    public partial class Control
    {
        /// <summary>The elements in a list FerroUI has of the control, each with a reference for the caller
        /// (<see cref="FerroImports.Elements"/>).</summary>
        private protected unsafe ulong[] ElementsOf(int list)
        {
            if (FerroHandle is not (not 0 and var handle) || !FerroNative.IsAvailable) return [];
            var handles = new ulong[FerroImports.Elements(handle, list, null, 0)];
            fixed (ulong* elements = handles) FerroImports.Elements(handle, list, elements, handles.Length);
            return handles;
        }

        private protected T[] ListOf<T>(int list) where T : AvaloniaObject => Array.ConvertAll(ElementsOf(list), static element => FerroObjects.Take<T>(element)!);

        private Dictionary<int, PartTemplate?>? _partTemplates { get => OfControl?.PartTemplates; set => MakeOfControl().PartTemplates = value; }

        /// <summary>Gives FerroUI a template it builds parts of this control with (<see cref="FerroElementBridge.SetPartTemplate"/>).
        /// FerroUI alone has them in its tree, so the control keeps the last <paramref name="most"/> of them.</summary>
        internal void SetPartTemplate(int kind, ITemplate<Control>? template, int most)
        {
            var part = template is null ? null : new PartTemplate(template, most);
            (_partTemplates ??= [])[kind] = part;
            FerroElementBridge.SetPartTemplate(FerroHandle, kind, part);
        }

        private sealed class PartTemplate(ITemplate<Control> template, int most) : ITemplate<Control>
        {
            private readonly Queue<Control> _built = new();

            public Control Build()
            {
                var part = template.Build();
                _built.Enqueue(part);
                if (_built.Count > most) _built.Dequeue();
                return part;
            }

            object? Avalonia.Styling.ITemplate.Build() => Build();
        }
    }

    public partial class TimePicker
    {
        /// <summary>The culture decides which clock it is.</summary>
        public TimePicker() => ClockIdentifierProperty.ReadBack(this);
    }

    /// <summary>FerroUI opens the menu where it belongs; <see cref="Open(Control)"/> does it from code.</summary>
    public partial class ContextMenu : Styling.ISetterValue
    {
        public void Open(Control? control) => FerroElementBridge.ShowFlyout(FerroHandle, control?.FerroHandle ?? 0, false);
        public override void Close() => FerroElementBridge.HideFlyout(FerroHandle, true);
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
