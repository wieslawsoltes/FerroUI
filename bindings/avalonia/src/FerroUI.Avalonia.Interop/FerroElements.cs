using System;
using System.Runtime.InteropServices;
using System.Threading;

namespace FerroUI.Avalonia.Interop;

/// <summary>The objects of .NET FerroUI has an object for. After a collection there is one look over them, and none has a finalizer: the runtime takes
/// its long way to make an object with one, and the collector keeps it for one collection more. What FerroUI has is given back once the memory of the
/// object of .NET is gone, which its weak handle tells: while finalizers run, one of them may bring the object back.</summary>
public static unsafe class FerroElements
{
    private struct Element { public ulong Handle; public nint Weak; public FerroRecord* Record; }

    /// <summary>Elements in memory the collector does not look at.</summary>
    private struct List
    {
        public Element* First;
        public int Count, Room;

        public void Add(in Element element)
        {
            if (Count == Room) First = (Element*)NativeMemory.Realloc(First, (nuint)(Room = Math.Max(1024, Room * 2)) * (nuint)sizeof(Element));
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
        lock (s_lock) s_young.Add(new Element { Handle = handle, Weak = weak, Record = (FerroRecord*)record });
    }

    /// <summary>As the other, for objects of .NET that come later: the class in the record of one is 0 until it is there.</summary>
    internal static void Add(ReadOnlySpan<FerroMade> all)
    {
        lock (s_lock)
            foreach (ref readonly var made in all)
                s_young.Add(new Element { Handle = made.Handle, Weak = ((FerroRecord*)made.Record)->Data, Record = (FerroRecord*)made.Record });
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
        List seen, grown = default;
        lock (s_lock) (seen, all, s_empty) = (all, s_empty, default);
        int kept = 0, left = 0;
        for (int i = 0; i < seen.Count; i++)
        {
            ref var element = ref seen.First[i];
            // Before the object: who takes one sets the class after it.
            if (element.Record != null && Volatile.Read(ref element.Record->Class) == 0) seen.First[kept++] = element;
            else if (GCHandle.FromIntPtr(element.Weak).Target is not { } target)
            {
                if (element.Record != null && element.Record->HasLeft)
                {
                    element.Record->HasLeft = false;
                    left++;
                }
                FerroHandleRegistry.ScheduleRelease(element.Handle, element.Weak);
            }
            else if (areYoung && GC.GetGeneration(target) >= GC.MaxGeneration) grown.Add(element);
            else seen.First[kept++] = element;
        }
        seen.Count = kept;
        lock (s_lock)
        {
            seen.AddAll(all);
            all.Count = 0;
            (all, s_empty) = (seen, all);
            s_old.AddAll(grown);
        }
        NativeMemory.Free(grown.First);
        if (left != 0) Tell(-left);
    }

    // What an element takes in FerroUI, about. The collector sees only the small object of .NET in front of it, and would let many wait that nobody
    // shows any more. It is told of them when they are an eighth of all there are: a collection looks at every object, so more of them may wait where
    // there are more, as the collector itself decides it by what it sees.
    private const int ElementSize = 4096, Least = 1024;
    private static readonly Lock s_telling = new();
    private static int s_waiting, s_told;

    /// <summary>An element left the tree, or came back.</summary>
    public static void SetLeft(nint record, bool left)
    {
        if (record == 0 || ((FerroRecord*)record)->HasLeft == left) return;
        ((FerroRecord*)record)->HasLeft = left;
        Tell(left ? 1 : -1);
    }

    private static void Tell(int count)
    {
        int others = Math.Abs(Interlocked.Add(ref s_waiting, count) - Volatile.Read(ref s_told));
        if (others < Least || others < FerroWeak.InUse / 8) return;
        lock (s_telling)
        {
            int more = Volatile.Read(ref s_waiting) - s_told;
            s_told += more;
            if (more > 0) GC.AddMemoryPressure((long)more * ElementSize);
            else if (more < 0) GC.RemoveMemoryPressure(-(long)more * ElementSize);
        }
    }
}
