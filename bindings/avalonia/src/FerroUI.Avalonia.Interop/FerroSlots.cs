using System.Numerics;
using System.Runtime.Intrinsics;

namespace FerroUI.Avalonia.Interop;

/// <summary>The values of properties where FerroUI keeps them (<c>slots.rs</c>): an object has eight slots, each with the number of its property.
/// Reading one takes no call and no copy, nor does writing one nobody in FerroUI has to hear of at once.</summary>
public static unsafe class FerroSlots
{
    /// <summary>The kind of the values that are objects of .NET: FerroUI has the place of one (<see cref="FerroHeld"/>).</summary>
    public const uint Object = 13;
    /// <summary>The bits of a meta word that count who borrows the value.</summary>
    private const int Borrows = 0xE000;

    private static readonly StoreLayout s_layout = Load();
    private static readonly nint s_presence = (nint)s_layout.Presence, s_ids = (nint)s_layout.Ids, s_meta = (nint)s_layout.Meta, s_payloads = (nint)s_layout.Payloads, s_rare = (nint)s_layout.Rare;
    private static readonly nint s_state = (nint)s_layout.State, s_generation = (nint)s_layout.Generation, s_initCount = (nint)s_layout.InitCount, s_holder = (nint)s_layout.Holder;
    private static readonly ushort s_arena = (ushort)s_layout.ArenaBit;
    private static readonly ulong s_higher = 1UL << (int)s_layout.HigherBit;
    private static readonly ulong* s_versions = FerroImports.InheritedVersions();

    private static StoreLayout Load()
    {
        FerroNative.EnsureLoaded();
        var layout = FerroImports.StoreLayout();
        return layout.Slots == 8 ? layout : throw new InvalidOperationException("The library of FerroUI keeps its values in another way.");
    }

    /// <summary>What the library says of the property of a class, or the kind 0.</summary>
    public static FerroSlotProperty Property(string owner, string name, bool isDirect = false)
    {
        FerroSlotProperty property = default;
        Span<byte> first = stackalloc byte[128], second = stackalloc byte[128];
        if (owner.Length + name.Length > 120) return default;
        fixed (byte* one = first, two = second)
            return FerroImports.SlotProperty(one, Encoding.UTF8.GetBytes(owner, first), two, Encoding.UTF8.GetBytes(name, second), isDirect, &property) ? property : default;
    }

    /// <summary>Registers a property of .NET in FerroUI.</summary>
    public static FerroSlotProperty Register(string name, nint owner, uint kind, void* value, bool inherits = false, bool isDataContext = false)
    {
        FerroSlotProperty property = default;
        var text = Encoding.UTF8.GetBytes(name);
        fixed (byte* bytes = text) return FerroImports.Property(bytes, text.Length, (void*)owner, kind, value, (inherits ? 1u : 0) | (isDataContext ? 2u : 0), &property) ? property : default;
    }

    /// <summary>How many times the initialization of an element has begun and not ended, where FerroUI counts it.</summary>
    public static ref int InitCount(nint element) => ref *(int*)(element + s_initCount);

    /// <summary>Whether an object may have a value of its own for a property: where not, nothing has to be asked.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static bool MayHave(nint target, uint id) => (*(ulong*)(target + s_presence) >> (int)(id & 63) & 1) != 0;

    /// <summary>The slot an object has for a property; -1 for none.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static int SlotOf(nint target, uint id)
    {
        uint hits = Vector128.Equals(Vector128.Load((ushort*)(target + s_ids)), Vector128.Create((ushort)id)).ExtractMostSignificantBits();
        return hits != 0 ? BitOperations.TrailingZeroCount(hits) : -1;
    }

    /// <summary>The address of the value an object has for a property, or null. <paramref name="elsewhere"/>: it may have one that is in no slot.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static byte* Find(nint target, uint id, out bool elsewhere)
    {
        elsewhere = false;
        if (!MayHave(target, id)) return null;
        int slot = SlotOf(target, id);
        if (slot < 0)
        {
            elsewhere = *(nint*)(target + s_rare) != 0;
            return null;
        }
        byte* payload = (byte*)target + s_payloads + slot * 8;
        return (*(ushort*)(target + s_meta + slot * 2) & s_arena) != 0 ? *(byte**)payload : payload;
    }

    /// <summary>The value of a property an object has none of its own for, null for the default. All that inherit from the same holder have
    /// it, so that only the first asks, until an inherited value changes: the property has the holder, the version, whether there is a value, and it.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static ulong* Inherited(nint target, in FerroSlotProperty property)
    {
        ulong* seen = property.Seen, holder = (ulong*)(target + s_holder);
        if (seen[0] != holder[0] || seen[1] != holder[1] || seen[2] != s_versions[0] + s_versions[1]) Inherit(target, in property);
        return seen[3] != 0 ? seen + 4 : null;
    }

    private static void Inherit(nint target, in FerroSlotProperty property)
    {
        ulong* seen = property.Seen, holder = (ulong*)(target + s_holder);
        seen[3] = FerroImports.SlotRead((void*)target, property.Address, property.Kind, seen + 4) == 0 ? 1UL : 0;
        // Reading may look something up; what it changes is another version.
        (seen[0], seen[1], seen[2]) = (holder[0], holder[1], s_versions[0] + s_versions[1]);
    }

    /// <summary>Writes a value where the object keeps it, or into a slot of its own when the object has none for the property and
    /// <paramref name="answer"/> (<see cref="FerroImports.Quiet"/>) has the meta word of one: false where FerroUI has to find a place for it.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static bool Write(nint target, FerroRecord* record, uint id, long answer, void* value, int size)
    {
        byte* at;
        if (MayHave(target, id))
        {
            int slot = SlotOf(target, id);
            ushort meta = slot < 0 ? (ushort)Borrows : *(ushort*)(target + s_meta + slot * 2);
            if ((meta & Borrows) != 0) return false;
            at = (byte*)target + s_payloads + slot * 8;
            if ((meta & s_arena) != 0) at = *(byte**)at;
            if (new ReadOnlySpan<byte>(at, size).SequenceEqual(new ReadOnlySpan<byte>(value, size))) return true;
        }
        else
        {
            ulong state = *(ulong*)(target + s_state);
            int slot = (int)(state & 15);
            if ((answer & 1L << 32) == 0 || slot == 8 || (state & s_higher) != 0) return false;
            at = (byte*)target + s_payloads + slot * 8;
            *(ulong*)at = 0;
            *(ushort*)(target + s_ids + slot * 2) = (ushort)id;
            *(ushort*)(target + s_meta + slot * 2) = (ushort)(answer >> 16);
            *(ulong*)(target + s_state) = state + 1;
            *(ulong*)(target + s_presence) |= 1UL << (int)(id & 63);
        }
        Unsafe.CopyBlockUnaligned(at, value, (uint)size);
        Changed(target, record, answer);
        return true;
    }

    /// <summary>The values of an object are others than before: what FerroUI has a copy of, it reads again, and it hears of the effects.</summary>
    public static void Changed(nint target, FerroRecord* record, long answer)
    {
        // Never zero: that is a copy that was not read yet.
        var generation = (uint*)(target + s_generation);
        if (++*generation == 0) *generation = 1;
        FerroChanges.Note(record, (uint)answer & 0xff);
    }

    /// <summary>The place of the object a slot has, where another one may take it: nobody else has a copy, and nothing came with the object
    /// (<c>Place</c> in <c>managed_object.rs</c>). Null where not.</summary>
    public static FerroObjectForm* FindPlace(nint target, uint id)
    {
        int slot = MayHave(target, id) ? SlotOf(target, id) : -1;
        if (slot < 0 || (*(ushort*)(target + s_meta + slot * 2) & Borrows) != 0) return null;
        byte* place = *(byte**)(target + s_payloads + slot * 8);
        return place != null && *(ulong*)(place + sizeof(FerroObjectForm)) == 1 ? (FerroObjectForm*)place : null;
    }
}
