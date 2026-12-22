#nullable enable
// The commands of a command bar: .NET has the lists an application fills, FerroUI decides which commands it shows.
using System.Collections.ObjectModel;

namespace Avalonia.Controls
{
    public partial class CommandBar
    {
        private readonly ObservableCollection<ICommandBarElement> _visible = new(), _overflow = new();

        public CommandBar()
        {
            VisiblePrimaryCommands = new ReadOnlyObservableCollection<ICommandBarElement>(_visible);
            OverflowItems = new ReadOnlyObservableCollection<ICommandBarElement>(_overflow);
            FerroImports.WatchElements(FerroHandle);
            SetCurrentValue(PrimaryCommandsProperty, new ObservableCollection<ICommandBarElement>());
            SetCurrentValue(SecondaryCommandsProperty, new ObservableCollection<ICommandBarElement>());
        }

        private void OnPrimaryChanged(object? commands, NotifyCollectionChangedEventArgs e) => Send(0, commands, e);
        private void OnSecondaryChanged(object? commands, NotifyCollectionChangedEventArgs e) => Send(1, commands, e);
        private void OnPrimaryCommandsChanged(object? before, object? now) => Follow(0, before, now, OnPrimaryChanged);
        private void OnSecondaryCommandsChanged(object? before, object? now) => Follow(1, before, now, OnSecondaryChanged);

        private void Follow(int list, object? before, object? now, NotifyCollectionChangedEventHandler changed)
        {
            if (before is INotifyCollectionChanged old) old.CollectionChanged -= changed;
            if (now is INotifyCollectionChanged commands) commands.CollectionChanged += changed;
            Send(list, now, new(NotifyCollectionChangedAction.Reset));
        }

        /// <summary>Gives FerroUI a change of a list; one that moved or cleared, the whole of it.</summary>
        private unsafe void Send(int list, object? commands, NotifyCollectionChangedEventArgs e)
        {
            bool isPart = e.Action is not (NotifyCollectionChangedAction.Reset or NotifyCollectionChangedAction.Move);
            var (at, removed) = isPart ? (Math.Max(e.NewStartingIndex, e.OldStartingIndex), e.OldItems?.Count ?? 0) : (0, int.MaxValue);
            var added = ((isPart ? e.NewItems : commands) as System.Collections.IEnumerable)?.Cast<object>().Select(static command => (command as Visual)?.FerroHandle ?? 0).ToArray() ?? [];
            fixed (ulong* elements = added) FerroImports.ChangeElements(FerroHandle, list, at, removed, elements, added.Length);
        }

        internal override void ElementMade(int what)
        {
            base.ElementMade(what);
            if (what != 4) return;
            Read(2, _visible);
            Read(3, _overflow);
        }

        private void Read(int list, ObservableCollection<ICommandBarElement> commands)
        {
            // Of those FerroUI has made itself, the line between the commands and the secondary ones.
            var found = Array.ConvertAll(ElementsOf(list), static handle => FerroObjects.Take<Control>(handle) as ICommandBarElement);
            for (int i = 0; i < found.Length; i++)
            {
                if (found[i] is not { } command || i < commands.Count && ReferenceEquals(commands[i], command)) continue;
                if (commands.IndexOf(command) is >= 0 and var old) commands.Move(old, i);
                else commands.Insert(i, command);
            }
            while (commands.Count > found.Length) commands.RemoveAt(commands.Count - 1);
        }
    }
}
