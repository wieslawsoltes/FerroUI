namespace FerroUI.Avalonia.Interop;

/// <summary>The objects of .NET FerroUI has an object for. After a collection there is one look over them, and none has a finalizer: the runtime takes
/// its long way to make an object with one, and the collector keeps it for one collection more. What FerroUI has is given back once the memory of the
/// object of .NET is gone, which its weak handle tells: while finalizers run, one of them may bring the object back.</summary>
public static unsafe class FerroElements
{
    /// <summary>Elements in memory the collector does not look at.</summary>
    private struct List
    {
        public FerroReleased* First;
        public int Count, Room;

        public void Add(in FerroReleased element)
        {
            if (Count == Room) First = (FerroReleased*)NativeMemory.Realloc(First, (nuint)(Room = Math.Max(1024, Room * 2)) * (nuint)sizeof(FerroReleased));
            First[Count++] = element;
        }

        public void AddAll(in List others)
        {
            for (int i = 0; i < others.Count; i++) Add(others.First[i]);
        }
    }

    private static readonly Lock s_lock = new();
    /// <summary>Those any collection may take, those only a full one takes, and an empty list for what comes during a look.</summary>
    private static List s_young, s_old, s_empty;

    static FerroElements() => _ = (new AfterCollection(false), new AfterCollection(true));

    /// <summary>FerroUI has an object for one of .NET from now on.</summary>
    public static void Add(nint weak, ulong handle, nint record)
    {
        lock (s_lock) s_young.Add(new FerroReleased { Handle = handle, Peer = weak, Record = (FerroRecord*)record });
    }

    /// <summary>As the other, for objects of .NET that come later: the class in the record of one is 0 until it is there.</summary>
    internal static void Add(ReadOnlySpan<FerroMade> all)
    {
        lock (s_lock)
            foreach (ref readonly var made in all)
                s_young.Add(new FerroReleased { Handle = made.Handle, Peer = (nint)made.Record->Data, Record = made.Record });
    }

    /// <summary>Nobody refers to one, so its finalizer runs after each collection that looked at its generation.</summary>
    private sealed class AfterCollection(bool isFull)
    {
        ~AfterCollection()
        {
            // One that is new is in the first generation; one that is kept comes to the last and stays there.
            if (isFull) GC.ReRegisterForFinalize(this);
            else _ = new AfterCollection(false);
            Look(ref isFull ? ref s_old : ref s_young, !isFull);
        }
    }

    /// <summary>Gives back what FerroUI has for those whose memory is gone. On the thread of the finalizers.</summary>
    private static void Look(ref List all, bool areYoung)
    {
        List seen, grown = default, gone = default;
        lock (s_lock) (seen, all, s_empty) = (all, s_empty, default);
        int kept = 0, left = 0;
        for (int i = 0; i < seen.Count; i++)
        {
            ref var element = ref seen.First[i];
            // Before the object: who takes one sets the class after it.
            if (element.Record != null && Volatile.Read(ref element.Record->Class) == 0) seen.First[kept++] = element;
            else if (GCHandle.FromIntPtr(element.Peer).Target is not { } target)
            {
                // FerroUI may put the element into a tree meanwhile, or let go of it: who takes the mark away counts it.
                if (element.Record != null && element.Record->HasLeft && Interlocked.Exchange(ref element.Record->HasLeft, false)) left++;
                gone.Add(element);
            }
            else if (areYoung && GC.GetGeneration(target) >= GC.MaxGeneration) grown.Add(element);
            else seen.First[kept++] = element;
        }
        seen.Count = kept;
        // All of them with one call, before anybody waits for the lists.
        FerroImports.ReleaseAllLater(gone.First, gone.Count);
        NativeMemory.Free(gone.First);
        if (left != 0) Interlocked.Add(ref *s_left, -left);
        lock (s_lock)
        {
            seen.AddAll(all);
            all.Count = 0;
            (all, s_empty) = (seen, all);
            s_old.AddAll(grown);
            kept = s_young.Count + s_old.Count;
        }
        NativeMemory.Free(grown.First);
        Looked(areYoung, kept);
    }

    // What an element takes in FerroUI, about. The collector sees only the small object of .NET in front of it, and would let many wait that nobody
    // shows any more. So it is asked to come where they take a third of the memory it looks after, and are an eighth of all there are: a collection
    // looks at every object, so more of them may wait where there are more. The pressure of memory the runtime has for this does not say when it
    // comes: it leaves five times as long as the last full collection took between two, in which tens of thousands leave.
    private const int ElementSize = 4096, Least = 4096;
    private static readonly int* s_left = FerroImports.Left();
    /// <summary>How many may be in no tree until the collector is asked; how many were in none after the last full collection, as somebody holds them; and
    /// the collections of more than the newest objects by the last look.</summary>
    private static int s_most = Least, s_held, s_collections;
    private static bool s_isFullAsked;

    /// <summary>Has the collector come where many elements are in no tree any more, which FerroUI counts: at first for those that were made lately, among
    /// which most of them are.</summary>
    public static void Weigh()
    {
        // Once until the look after it.
        if (Volatile.Read(ref *s_left) >= Volatile.Read(ref s_most) && Interlocked.Exchange(ref s_most, int.MaxValue) != int.MaxValue) GC.Collect(1);
    }

    /// <summary>After a look, with the count of all: those that still wait have been there for long or are held, which a full collection finds out
    /// beside the program.</summary>
    private static void Looked(bool areYoung, int count)
    {
        int left = Volatile.Read(ref *s_left), room = (int)Math.Clamp(GC.GetTotalMemory(false) / 3 / ElementSize, Math.Max(Least, count / 8), int.MaxValue / 2);
        bool isDone = s_collections != (s_collections = GC.CollectionCount(1));
        if (!areYoung) (s_held, s_isFullAsked) = (left, false);
        else if (isDone && !s_isFullAsked && left - s_held >= room)
        {
            s_isFullAsked = true;
            GC.Collect(GC.MaxGeneration, GCCollectionMode.Forced, blocking: false);
        }
        Volatile.Write(ref s_most, (s_isFullAsked ? left : Math.Min(left, s_held)) + room);
    }
}
