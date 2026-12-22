namespace FerroUI.Avalonia.Interop;

/// <summary>How a list of .NET changed, as FerroUI is told it: 0 added, 1 removed, 2 replaced, 3 moved, 4 all new.</summary>
public readonly record struct FerroItemsChange(int What, int Index, int Count, int Target)
{
    public static FerroItemsChange Of(System.Collections.Specialized.NotifyCollectionChangedEventArgs e, int count) => e switch
    {
        { Action: System.Collections.Specialized.NotifyCollectionChangedAction.Add, NewStartingIndex: >= 0 and var at, NewItems: { } added } => new(0, at, added.Count, 0),
        { Action: System.Collections.Specialized.NotifyCollectionChangedAction.Remove, OldStartingIndex: >= 0 and var at, OldItems: { } removed } => new(1, at, removed.Count, 0),
        { Action: System.Collections.Specialized.NotifyCollectionChangedAction.Replace, NewStartingIndex: >= 0 and var at, OldItems: { } old, NewItems: { } now } when old.Count == now.Count => new(2, at, now.Count, 0),
        { Action: System.Collections.Specialized.NotifyCollectionChangedAction.Move, OldStartingIndex: >= 0 and var from, NewStartingIndex: >= 0 and var to, OldItems: { } moved } => new(3, from, moved.Count, to),
        _ => new(4, 0, count, 0),
    };
}
