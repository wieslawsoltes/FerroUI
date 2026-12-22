#nullable enable
// The commands of a command bar: .NET has the lists an application fills, FerroUI decides which commands it shows.
using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Collections.Specialized;
using System.Linq;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Controls
{
    public partial class CommandBar
    {
        private readonly ObservableCollection<ICommandBarElement> _visible = new(), _overflow = new();
        private readonly List<ICommandBarElement>[] _sent = [new(), new()];

        public CommandBar()
        {
            VisiblePrimaryCommands = new ReadOnlyObservableCollection<ICommandBarElement>(_visible);
            OverflowItems = new ReadOnlyObservableCollection<ICommandBarElement>(_overflow);
            if (FerroHandle is not 0 and var handle && FerroNative.IsAvailable) FerroImports.WatchElements(EnsureElement(handle));
            SetCurrentValue(PrimaryCommandsProperty, new ObservableCollection<ICommandBarElement>());
            SetCurrentValue(SecondaryCommandsProperty, new ObservableCollection<ICommandBarElement>());
        }

        [Avalonia.Metadata.Content]
        public IList<ICommandBarElement> PrimaryCommands { get => Commands(PrimaryCommandsProperty); set => SetValue(PrimaryCommandsProperty, value); }
        public IList<ICommandBarElement> SecondaryCommands { get => Commands(SecondaryCommandsProperty); set => SetValue(SecondaryCommandsProperty, value); }

        /// <summary>A bar always has its lists.</summary>
        private IList<ICommandBarElement> Commands(StyledProperty<IList<ICommandBarElement>> property)
        {
            if (GetValue(property) is { } commands) return commands;
            SetCurrentValue(property, commands = new ObservableCollection<ICommandBarElement>());
            return commands;
        }

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property != PrimaryCommandsProperty && change.Property != SecondaryCommandsProperty) return;
            NotifyCollectionChangedEventHandler changed = change.Property == PrimaryCommandsProperty ? OnPrimaryChanged : OnSecondaryChanged;
            if (change.OldValue is INotifyCollectionChanged before) before.CollectionChanged -= changed;
            if (change.NewValue is INotifyCollectionChanged after) after.CollectionChanged += changed;
            Send(change.Property == PrimaryCommandsProperty ? 0 : 1, change.NewValue as IList<ICommandBarElement>);
        }

        private void OnPrimaryChanged(object? sender, NotifyCollectionChangedEventArgs e) => Send(0, sender as IList<ICommandBarElement>);
        private void OnSecondaryChanged(object? sender, NotifyCollectionChangedEventArgs e) => Send(1, sender as IList<ICommandBarElement>);

        /// <summary>Gives FerroUI what differs from the list it has.</summary>
        private unsafe void Send(int list, IList<ICommandBarElement>? commands)
        {
            var sent = _sent[list];
            int length = commands?.Count ?? 0, start = 0, end = 0;
            while (start < length && start < sent.Count && ReferenceEquals(commands![start], sent[start])) start++;
            while (end < length - start && end < sent.Count - start && ReferenceEquals(commands![length - 1 - end], sent[sent.Count - 1 - end])) end++;
            int removed = sent.Count - start - end;
            var added = commands?.Skip(start).Take(length - start - end).ToArray() ?? [];
            if (removed == 0 && added.Length == 0) return;
            var gone = sent.GetRange(start, removed);
            sent.RemoveRange(start, removed);
            sent.InsertRange(start, added);
            if (FerroHandle is not (not 0 and var handle) || !FerroNative.IsAvailable) return;
            foreach (var command in added)
                if (command is Control { Parent: null } control) AdoptLogicalChild(control);
            var handles = Array.ConvertAll(added, static command => command is Visual { FerroHandle: not 0 and var own } visual ? visual.EnsureElement(own) : 0);
            fixed (ulong* elements = handles) FerroImports.ChangeElements(handle, list, start, removed, elements, handles.Length);
            foreach (var command in added) (command as Visual)?.WatchAttachment();
            foreach (var command in gone)
                if (command is Control control && !_sent[0].Contains(command) && !_sent[1].Contains(command)) ReleaseLogicalChild(control);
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
            var handles = ElementsOf(list);
            int count = handles.Length;
            // Of those FerroUI has made itself, the line between the commands and the secondary ones.
            var found = Array.ConvertAll(handles, static handle => Existing<Control>(handle, static () => new CommandBarSeparator()) as ICommandBarElement);
            for (int i = 0; i < count; i++)
            {
                if (found[i] is not { } command || i < commands.Count && ReferenceEquals(commands[i], command)) continue;
                if (commands.IndexOf(command) is >= 0 and var old) commands.Move(old, i);
                else commands.Insert(i, command);
            }
            while (commands.Count > count) commands.RemoveAt(commands.Count - 1);
        }
    }
}
