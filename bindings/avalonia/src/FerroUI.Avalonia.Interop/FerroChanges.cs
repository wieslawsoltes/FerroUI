using System;
using System.Numerics;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Runtime.Intrinsics;

namespace FerroUI.Avalonia.Interop;

/// <summary>What both sides know of an object that has one of .NET (<c>records.rs</c>).</summary>
[StructLayout(LayoutKind.Explicit, Size = 64)]
public struct FerroRecord
{
    /// <summary>The weak handle of the object of .NET.</summary>
    [FieldOffset(8)] public nint Data;
    /// <summary>The properties whose changes are heard at once: a mark for the lower part of the ID, and one for the upper part.</summary>
    [FieldOffset(16)] public ulong Watch;
    [FieldOffset(36)] public uint WatchHigh;
    /// <summary>The effects of what was written and not taken yet.</summary>
    [FieldOffset(24)] public uint Dirty;
    /// <summary>FerroUI tells the object what happens to it: it was made after its class was told (<see cref="FerroClasses.SetHooks"/>).</summary>
    [FieldOffset(48)] public bool IsKnown;
    /// <summary>The element left the tree: it may wait for the collector (<see cref="FerroElements"/>).</summary>
    [FieldOffset(49)] public bool HasLeft;
    /// <summary>The number of the class in .NET (<see cref="FerroClasses"/>).</summary>
    [FieldOffset(52)] public int Class;
    /// <summary>Those of <see cref="Watch"/> somebody in .NET listens to: FerroUI tells .NET no others.</summary>
    [FieldOffset(56)] public ulong Heard;

    /// <summary>Whether somebody may hear a property at once: both its marks are set.</summary>
    public readonly bool Hears(uint id) => (Watch >> (int)id & WatchHigh >> (int)(id >> 6) & 1) != 0;
}

/// <summary>The object of FerroUI for one of .NET, its record and its handle.</summary>
[StructLayout(LayoutKind.Sequential)]
public struct FerroMade
{
    public nint Object;
    public nint Record;
    public ulong Handle;
}

/// <summary>Writes values where FerroUI keeps them, and notes what they have an effect on: FerroUI takes the notes in bulk before anything
/// looks at a layout or a drawing (<c>changes.rs</c>).</summary>
public static unsafe partial class FerroChanges
{
    [StructLayout(LayoutKind.Sequential)]
    private struct List { public uint Count, Capacity; public FerroRecord* First; }

    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_changes")] private static partial List* Changes();
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_hearing_version")] private static partial uint* HearingVersion();
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_changes_wait")] private static partial int Wait();
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_changes_take")] private static partial int TakeAll();
    /// <summary>-1 where the changes of a property are heard on the objects of a class, else what they have an effect on (<see cref="Write"/>).</summary>
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_quiet")] public static partial long Quiet(nint target, nint property, uint kind);

    /// <summary>Nobody in .NET hears a property of the objects of a class: FerroUI does not tell its changes, whoever makes them.</summary>
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_store_unheard")] public static partial void Unheard(nint property, uint type);
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_store_heard")] public static partial void Heard(nint property);

    /// <summary>FerroUI has a property of its own beside one of .NET: a style gives both their values.</summary>
    public static void Pair(nint property, nint own) => FerroImports.StorePair((void*)property, (void*)own);

    private static List* s_list;
    private static readonly uint* s_version = HearingVersion();

    /// <summary>Changes with every answer of <see cref="Quiet"/>.</summary>
    public static uint Version => *s_version;

    /// <summary>The objects whose changes FerroUI has not taken yet.</summary>
    public static int Waiting => s_list != null ? (int)s_list->Count : 0;

    /// <summary>Writes a value into the slot of a property that nobody hears (<paramref name="answer"/> of <see cref="Quiet"/>): false where
    /// FerroUI has to find a place for it.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static bool Write(nint target, nint record, uint id, long answer, void* value, int size)
    {
        if (!FerroSlots.Put(target, id, answer, value, size, out bool isNew)) return false;
        if (isNew) Note((FerroRecord*)record, (uint)answer & 0xff);
        return true;
    }

    /// <summary>Somebody in .NET hears the properties with these marks. From any thread: FerroUI adds to them on its own.</summary>
    public static void Hear(nint record, ulong low, uint high)
    {
        System.Threading.Interlocked.Or(ref ((FerroRecord*)record)->Heard, low);
        System.Threading.Interlocked.Or(ref ((FerroRecord*)record)->Watch, low);
        System.Threading.Interlocked.Or(ref ((FerroRecord*)record)->WatchHigh, high);
    }

    /// <summary>The number of the class of an object with a record, 0 without one, and what .NET holds the object by.</summary>
    public static int ClassOf(nint record) => record != 0 ? ((FerroRecord*)record)->Class : 0;
    public static System.Runtime.InteropServices.GCHandle DataOf(nint record) => System.Runtime.InteropServices.GCHandle.FromIntPtr(((FerroRecord*)record)->Data);

    /// <summary>Whether nobody hears the changes of a property on the object with a record, and the number of its class.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static bool IsUnheard(nint record, uint id, out int type)
    {
        type = ((FerroRecord*)record)->Class;
        return !((FerroRecord*)record)->Hears(id);
    }

    /// <summary>Takes the value of a property that nobody hears out of its slot: false where something else gives one, or FerroUI has to.</summary>
    public static bool Clear(nint target, nint record, uint id, long answer, bool isDefault)
    {
        if (!FerroSlots.Take(target, id, answer)) return false;
        if (!isDefault) Note((FerroRecord*)record, (uint)answer & 0xff);
        return true;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static void Note(FerroRecord* record, uint effects)
    {
        uint before = record->Dirty;
        if (before == 0 && effects != 0) Add(record, effects);
        else record->Dirty = before | effects;
    }

    private static void Add(FerroRecord* record, uint effects)
    {
        var list = s_list;
        if (list == null) s_list = list = Changes();
        // Room first: a record that is marked is in the list. Who hears of the changes taken here may note this one too.
        if (list->Count == list->Capacity) FerroNative.Check(TakeAll());
        uint before = record->Dirty;
        record->Dirty = before | effects;
        if (before != 0) return;
        (&list->First)[list->Count++] = record;
        if (list->Count == 1) FerroNative.Check(Wait());
    }

    /// <summary>Has FerroUI take the notes: before every call that may look at what they are about.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void TakeIfPending()
    {
        if (s_list != null && s_list->Count != 0) FerroNative.Check(TakeAll());
    }
}

public static unsafe partial class FerroSlots
{
    /// <summary>The bits of a meta word that count who borrows the value.</summary>
    private const int Borrows = 0xE000;

    /// <summary>Writes a value where the object keeps it, or into a slot of its own when the object has none for the property and
    /// <paramref name="answer"/> has the meta word of one. <paramref name="isNew"/>: it is another value than before.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    internal static bool Put(nint target, uint id, long answer, void* value, int size, out bool isNew)
    {
        var store = (byte*)target;
        ulong bit = 1UL << (int)(id & 63);
        isNew = false;
        if ((*(ulong*)(store + s_presence) & bit) != 0)
        {
            uint hits = Vector128.Equals(Vector128.Load((ushort*)(store + s_ids)), Vector128.Create((ushort)id)).ExtractMostSignificantBits();
            if (hits == 0) return false;
            int slot = BitOperations.TrailingZeroCount(hits);
            ushort meta = *(ushort*)(store + s_meta + slot * 2);
            if ((meta & Borrows) != 0) return false;
            byte* at = store + s_payloads + slot * 8;
            if ((meta & s_arena) != 0) at = *(byte**)at;
            if (new ReadOnlySpan<byte>(at, size).SequenceEqual(new ReadOnlySpan<byte>(value, size))) return true;
            Unsafe.CopyBlockUnaligned(at, value, (uint)size);
        }
        else
        {
            ulong state = *(ulong*)(store + s_state);
            int slot = (int)(state & 15);
            if ((answer & 1L << 32) == 0 || slot == 8 || (state & s_higher) != 0) return false;
            *(ulong*)(store + s_payloads + slot * 8) = 0;
            Unsafe.CopyBlockUnaligned(store + s_payloads + slot * 8, value, (uint)size);
            *(ushort*)(store + s_ids + slot * 2) = (ushort)id;
            *(ushort*)(store + s_meta + slot * 2) = (ushort)(answer >> 16);
            *(ulong*)(store + s_state) = state + 1;
            *(ulong*)(store + s_presence) |= bit;
        }
        // Never zero: that is a copy that was not read yet.
        if (++*(uint*)(store + s_generation) == 0) *(uint*)(store + s_generation) = 1;
        isNew = true;
        return true;
    }

    /// <summary>Whether nothing but its slots gives an object values: no style, source or binding.</summary>
    public static bool HasOnlySlots(nint target) => *(nint*)((byte*)target + s_rare) == 0;

    /// <summary>Empties the slot of a property on an object with nothing but slots: no styles, sources or bindings, and nothing going on.</summary>
    internal static bool Take(nint target, uint id, long answer)
    {
        var store = (byte*)target;
        ulong state = *(ulong*)(store + s_state);
        if (!HasOnlySlots(target) || (state >> 16 & 0xffff) != 0) return false;
        var ids = (ushort*)(store + s_ids);
        var metas = (ushort*)(store + s_meta);
        var payloads = (ulong*)(store + s_payloads);
        int last = (int)(state & 15) - 1, slot = last;
        while (slot >= 0 && ids[slot] != id) slot--;
        // Only a value that nobody borrows, and that owns nothing.
        if (slot < 0 || metas[slot] != (ushort)(answer >> 16)) return slot < 0;
        (ids[slot], metas[slot], payloads[slot]) = (ids[last], metas[last], payloads[last]);
        (ids[last], metas[last], payloads[last]) = (ushort.MaxValue, 0, 0);
        *(ulong*)(store + s_state) = state - 1;
        ulong presence = 0;
        for (int i = 0; i < last; i++) presence |= 1UL << (ids[i] & 63);
        *(ulong*)(store + s_presence) = presence;
        if (++*(uint*)(store + s_generation) == 0) *(uint*)(store + s_generation) = 1;
        return true;
    }
}
