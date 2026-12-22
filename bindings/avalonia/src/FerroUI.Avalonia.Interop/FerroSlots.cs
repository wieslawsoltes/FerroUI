using System.Numerics;
using System.Runtime.Intrinsics;

namespace FerroUI.Avalonia.Interop;

/// <summary>The values of properties where FerroUI keeps them (<c>slots.rs</c>): an object has eight slots, each with the number of its property.
/// Reading one takes no call and no copy, nor does writing one nobody in FerroUI has to hear of at once.</summary>
public static unsafe class FerroSlots
{
    /// <summary>The kind of the values that are objects of .NET: FerroUI has the place of one (<see cref="FerroHeld"/>).</summary>
    public const uint Object = 13;

    private static readonly StoreLayout s_layout = Load();
    private static readonly nint s_presence = (nint)s_layout.Presence, s_ids = (nint)s_layout.Ids, s_meta = (nint)s_layout.Meta, s_payloads = (nint)s_layout.Payloads, s_rare = (nint)s_layout.Rare;
    private static readonly nint s_state = (nint)s_layout.State, s_generation = (nint)s_layout.Generation, s_initCount = (nint)s_layout.InitCount, s_holder = (nint)s_layout.Holder;
    private static readonly ushort s_arena = (ushort)s_layout.ArenaBit;
    private static readonly ulong s_higher = 1UL << (int)s_layout.HigherBit;
    private static readonly ulong* s_version = FerroImports.InheritedVersion();

    private static StoreLayout Load()
    {
        FerroNative.EnsureLoaded();
        var layout = FerroImports.StoreLayout();
        return layout.Slots == 8 ? layout : throw new InvalidOperationException("The library of FerroUI keeps its values in another way.");
    }

    /// <summary>How many times the initialization of an element has begun and not ended, where FerroUI counts it.</summary>
    public static ref int InitCount(nint element) => ref *(int*)(element + s_initCount);

    /// <summary>Whether an object may have a value of its own for a property: where not, nothing has to be asked.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static bool MayHave(nint target, uint id) => (*(ulong*)(target + s_presence) >> (int)(id & 63) & 1) != 0;

    /// <summary>The slot an object has for a property; -1 for none.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static int SlotOf(nint target, uint id)
    {
        uint hits = MayHave(target, id) ? Vector128.Equals(Vector128.Load((ushort*)(target + s_ids)), Vector128.Create((ushort)id)).ExtractMostSignificantBits() : 0;
        return hits != 0 ? BitOperations.TrailingZeroCount(hits) : -1;
    }

    /// <summary>Where the value of a slot is.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static byte* At(nint target, int slot)
    {
        byte* payload = (byte*)target + s_payloads + slot * 8;
        return (*(ushort*)(target + s_meta + slot * 2) & s_arena) != 0 ? *(byte**)payload : payload;
    }

    /// <summary>Whether FerroUI reads the value of a slot now: the upper bits of the meta word count who does.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static bool IsLent(nint target, int slot) => *(ushort*)(target + s_meta + slot * 2) >= 0x2000;

    /// <summary>Whether an object without a slot for a property may have a value for it elsewhere.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static bool HasElsewhere(nint target, uint id) => MayHave(target, id) && *(nint*)(target + s_rare) != 0;

    /// <summary>The value of an inherited property an object has none of its own for, null for the default. All below the same holder have the same, so
    /// that only the first asks, until an inherited value changes: the property has the holder, the version, whether there is a value (2 for one FerroUI has
    /// in the property beside), and it.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static ulong* Inherited(nint target, in FerroSlotProperty property)
    {
        ulong* seen = property.Seen;
        if (seen[0] != *(ulong*)(target + s_holder) || seen[1] != *s_version) Inherit(target, in property);
        return seen[2] == 1 ? seen + 4 : null;
    }

    private static void Inherit(nint target, in FerroSlotProperty property)
    {
        ulong* seen = property.Seen;
        seen[2] = FerroImports.SlotRead((void*)target, property.Address, property.Kind, seen + 4) switch { 0 => 1UL, 2 => 2, _ => 0 };
        // Reading may look something up; what it changes is another version.
        (seen[0], seen[1]) = (*(ulong*)(target + s_holder), *s_version);
    }

    /// <summary>Writes a value into a slot of its own where the object has none for the property and <paramref name="answer"/>
    /// (<see cref="FerroImports.Quiet"/>) has the meta word of one: false where FerroUI has to find a place for it.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static bool Add(nint target, uint id, long answer, void* value, int size)
    {
        ulong state = *(ulong*)(target + s_state);
        int slot = (int)(state & 15);
        if (MayHave(target, id) || (answer & 1L << 32) == 0 || slot == 8 || (state & s_higher) != 0) return false;
        byte* at = (byte*)target + s_payloads + slot * 8;
        *(ulong*)at = 0;
        Unsafe.CopyBlockUnaligned(at, value, (uint)size);
        *(ushort*)(target + s_ids + slot * 2) = (ushort)id;
        *(ushort*)(target + s_meta + slot * 2) = (ushort)(answer >> 16);
        *(ulong*)(target + s_state) = state + 1;
        *(ulong*)(target + s_presence) |= 1UL << (int)(id & 63);
        return true;
    }

    /// <summary>The values of an object are others than before: what FerroUI has a copy of, it reads again, and it hears of the effects
    /// (<see cref="FerroChanges.Note"/>) that are any: a measure or an arrangement that is not valid does not become it again, and what is in no window is
    /// not drawn. So an element nobody has laid out yet has none. The lowest four bits of <paramref name="noted"/> are the effects, the first two of which
    /// are those of the byte of the layout.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void Changed(nint target, FerroRecord* record, uint noted)
    {
        if ((noted & 3) != 0) noted &= FerroLayout.Valid(target) | ~3u;
        if ((noted & 12) != 0 && !FerroTrees.IsInVisualTree(target)) noted &= ~12u;
        // Never zero: that is a copy that was not read yet.
        var generation = (uint*)(target + s_generation);
        if (++*generation == 0) *generation = 1;
        FerroChanges.Note(record, noted);
    }

    /// <summary>The place of the object a slot has, where another one may take it: nobody else has a copy, and nothing came with the object
    /// (<c>Place</c> in <c>managed_object.rs</c>). Null where not.</summary>
    public static FerroObjectForm* PlaceAt(nint target, int slot)
    {
        byte* place = *(byte**)At(target, slot);
        return !IsLent(target, slot) && place != null && *(ulong*)(place + sizeof(FerroObjectForm)) == 1 ? (FerroObjectForm*)place : null;
    }
}
