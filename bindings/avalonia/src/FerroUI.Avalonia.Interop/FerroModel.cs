using System;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

using FerroAbi = FerroUI.Abi.FerroUI_Avalonia_Interop.FerroAbi;

namespace FerroUI.Avalonia.Interop;

/// <summary>What happens to a selection model (<c>managed_selection.rs</c>).</summary>
public enum FerroModelEvent
{
    Property, Indexes, Lost, Reset, Selection,
}

public interface IFerroModel
{
    void OnModelEvent(FerroModelEvent what, ReadOnlySpan<int> values);
}

/// <summary>The selection model FerroUI has for one of .NET: of its own, or that of a control.</summary>
public sealed unsafe class FerroModel
{
    private readonly nint _owner;

    public ulong Handle { get; }

    public FerroModel(IFerroModel owner, ulong control = 0)
    {
        FerroNative.EnsureUiInitialized();
        FerroSharedRing.FlushIfPending();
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

    /// <summary>How many items it has, or -1 for none.</summary>
    public void SetSource(int count) => FerroElementBridge.Call(() => FerroImports.ModelSource(Handle, count));
    public void ItemsChanged(FerroItemsChange change) => FerroElementBridge.Call(() => FerroImports.ModelItems(Handle, change.What, change.Index, change.Count, change.Target));
    public void GiveTo(ulong control) => FerroElementBridge.Call(() => FerroImports.ModelGive(control, Handle));

    /// <summary>Gives it the selection of another model, as <see cref="Ranges"/> has it.</summary>
    public void Set(int[] ranges, int selectedIndex, int anchor) => FerroElementBridge.Call(() => { fixed (int* first = ranges) return FerroImports.ModelSet(Handle, first, ranges.Length / 2, selectedIndex, anchor); });

    /// <summary>The selected indexes as pairs of a first and a last one.</summary>
    public int[] Ranges()
    {
        int[] ranges = [];
        while (true)
        {
            int count;
            fixed (int* first = ranges) count = FerroImports.ModelRanges(Handle, first, ranges.Length / 2);
            if (count * 2 <= ranges.Length) return ranges.Length == count * 2 ? ranges : ranges[..(count * 2)];
            ranges = new int[count * 2];
        }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void OnEvent(void* owner, int what, int* values, int count)
    {
        try { (GCHandle.FromIntPtr((nint)owner).Target as IFerroModel)?.OnModelEvent((FerroModelEvent)what, new ReadOnlySpan<int>(values, count)); }
        catch (Exception e) { FerroElementBridge.Failed(e); }
    }
}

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
