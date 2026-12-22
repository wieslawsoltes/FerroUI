using System.Collections.Specialized;

using FerroAbi = FerroUI.Abi.FerroUI_Avalonia_Interop.FerroAbi;

namespace FerroUI.Avalonia.Interop;

public interface IFerroModel
{
    void OnModelEvent(FerroModelEvent what, ReadOnlySpan<int> values);
}

/// <summary>The selection model FerroUI has for one of .NET: of its own, or that of a control. Ranges are pairs of a first and a last index.</summary>
public sealed unsafe partial class FerroModel
{
    private readonly nint _owner;

    public ulong Handle { get; }

    public FerroModel(IFerroModel owner, ulong control = 0)
    {
        FerroNative.EnsureUiInitialized();
        FerroChanges.TakeIfPending();
        _owner = GCHandle.ToIntPtr(GCHandle.Alloc(owner, GCHandleType.Weak));
        ulong handle;
        FerroNative.Check(control == 0 ? FerroImports.ModelNew((void*)_owner, &OnEvent, &handle) : FerroImports.ModelOf(control, (void*)_owner, &OnEvent, &handle));
        Handle = handle;
    }

    ~FerroModel()
    {
        var (owner, handle) = (_owner, Handle);
        FerroNative.PostToUiThread(() =>
        {
            FerroImports.ModelForget((void*)owner);
            if (handle != 0) FerroAbi.ferro_opaque_release(handle);
            GCHandle.FromIntPtr(owner).Free();
        });
    }

    public void ItemsChanged(FerroItemsChange change) => ItemsChanged(change.What, change.Index, change.Count, change.Target);

    /// <summary>The ranges of the selected indexes.</summary>
    public int[] Ranges()
    {
        Span<int> ranges = stackalloc int[32];
        int count = FerroImports.ModelRanges(Handle, ranges);
        if (count > ranges.Length) FerroImports.ModelRanges(Handle, ranges = new int[count]);
        return ranges[..count].ToArray();
    }
}

/// <summary>How a list of .NET changed, as FerroUI is told it: 0 added, 1 removed, 2 replaced, 3 moved, 4 all new.</summary>
public readonly record struct FerroItemsChange(int What, int Index, int Count, int Target)
{
    public static FerroItemsChange Of(NotifyCollectionChangedEventArgs e, int count) => e switch
    {
        { Action: NotifyCollectionChangedAction.Add, NewStartingIndex: >= 0 and var at, NewItems: { } added } => new(0, at, added.Count, 0),
        { Action: NotifyCollectionChangedAction.Remove, OldStartingIndex: >= 0 and var at, OldItems: { } removed } => new(1, at, removed.Count, 0),
        { Action: NotifyCollectionChangedAction.Replace, NewStartingIndex: >= 0 and var at, OldItems: { } old, NewItems: { } now } when old.Count == now.Count => new(2, at, now.Count, 0),
        { Action: NotifyCollectionChangedAction.Move, OldStartingIndex: >= 0 and var from, NewStartingIndex: >= 0 and var to, OldItems: { } moved } => new(3, from, moved.Count, to),
        _ => new(4, 0, count, 0),
    };
}
