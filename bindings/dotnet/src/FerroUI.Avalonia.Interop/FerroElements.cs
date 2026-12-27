namespace FerroUI.Avalonia.Interop;

/// <summary>The objects of .NET FerroUI has an object for: it has the lists (<c>managed_collected.rs</c>), and after a collection there is one look over
/// those it may have taken. What FerroUI has is given back once the memory of the object of .NET is gone, which its weak handle tells: while finalizers
/// run, one of them may bring the object back.</summary>
public static unsafe class FerroElements
{
    /// <summary>How many elements are in no tree any more, how many may be until the collector is asked, and whether it is to look at those made lately (1).</summary>
    private static readonly int* s_left = FerroImports.Left();

    static FerroElements() => _ = (new AfterCollection(false), new AfterCollection(true));

    /// <summary>FerroUI has an object for one of .NET from now on, at the address this gives.</summary>
    public static nint Add(nint weak, ulong handle) => (nint)FerroImports.ElementsAdd(handle, weak);

    /// <summary>Objects that were made ready, of which the first ones have a weak handle, have one each. How many had none. No object is made before its handle is
    /// from here, from <see cref="Own"/> or from <see cref="Add"/>, so there is a look after every collection from the first one on.</summary>
    public static int Fill(FerroMade* made, int count)
    {
        int known = count;
        if (Volatile.Read(ref s_left[2]) == 1) { Volatile.Write(ref s_left[2], 2); GC.Collect(0); }
        while (known > 0 && made[known - 1].Record->Data == null) made[--known].Record->Data = (void*)GCHandle.ToIntPtr(GCHandle.Alloc(null, GCHandleType.WeakTrackResurrection));
        return count - known;
    }

    /// <summary>An object that is no element owns a handle from now on: its place, for <see cref="FerroOwners.Give"/> (<c>managed_owned.rs</c>).</summary>
    public static ulong Own(object owner, ulong handle)
    {
        var place = FerroOwners.Take(FerroNative.IsUiThread);
        if (place->Weak == 0) place->Weak = GCHandle.ToIntPtr(FerroWeak.For(owner)); else { var weak = GCHandle.FromIntPtr(place->Weak); weak.Target = owner; }
        return FerroOwners.Hold(place, handle);
    }

    /// <summary>Nobody refers to one, so its finalizer runs after each collection that looked at its generation.</summary>
    private sealed class AfterCollection(bool isFull)
    {
        ~AfterCollection()
        {
            // Again for what a collection took meanwhile. One for the next is made last, or a collection finds it here and it comes to those that few look at.
            for (int seen = -1; seen != GC.CollectionCount(0); Look(isFull)) seen = GC.CollectionCount(0);
            if (isFull) GC.ReRegisterForFinalize(this); else _ = new AfterCollection(false);
        }
    }

    /// <summary>Finds out whose memory is gone, and which only a full collection takes from now on. On the thread of the finalizers.</summary>
    private static void Look(bool isFull)
    {
        int count;
        // Some at a time: each call gives back what those among the ones before have owned that are gone.
        while (FerroImports.ElementsLook(isFull, &count) is var element && count > 0)
            for (var end = element + count; element < end; element++)
            {
                // Before the object: who takes one sets the class after it.
                if (element->Record != null && Volatile.Read(ref element->Record->Class) == 0) continue;
                nint found = GCHandle.FromIntPtr(element->Peer).Target is not { } target ? 2 : !isFull && GC.GetGeneration(target) >= GC.MaxGeneration ? 1 : 0;
                element->Record = (FerroRecord*)((nint)element->Record | found);
                (GCHandle.FromIntPtr(element->Peer).Target as IFerroHolder)?.Forget();
            }
        FerroOwners.Tell();
        if (FerroImports.ElementsLooked(isFull, GC.GetTotalMemory(false), GC.CollectionCount(1))) GC.Collect(GC.MaxGeneration, GCCollectionMode.Forced, blocking: false);
    }

    /// <summary>Has the collector come where many elements are in no tree any more, which FerroUI counts: at first for those that were made lately, among
    /// which most of them are.</summary>
    public static void Weigh()
    {
        // Once until the look after it.
        if (Volatile.Read(ref *s_left) >= Volatile.Read(ref s_left[1]) && Interlocked.Exchange(ref s_left[1], int.MaxValue) != int.MaxValue) GC.Collect(1);
    }
}
