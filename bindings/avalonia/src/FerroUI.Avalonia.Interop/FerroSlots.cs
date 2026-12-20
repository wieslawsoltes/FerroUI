using System;
using System.Numerics;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Runtime.Intrinsics;
using System.Text;

namespace FerroUI.Avalonia.Interop;

/// <summary>A property whose values .NET reads in the memory of FerroUI (<c>slots.rs</c>).</summary>
[StructLayout(LayoutKind.Sequential)]
public unsafe struct FerroSlotProperty
{
    public nint Address;
    public uint Id;
    /// <summary>The type of the values: 1 for an enumeration, as a number in 64 bits; 0 for none .NET reads.</summary>
    public uint Kind;
    /// <summary>How many objects hold a value of it, where it is inherited: without one all have the default.</summary>
    public uint* Holders;
}

/// <summary>What the property of FerroUI beside one of .NET gets for an object of .NET (<c>Counterpart</c> in <c>slots.rs</c>).</summary>
[StructLayout(LayoutKind.Sequential)]
public struct FerroCounterpart
{
    public nint Property;
    public long Id;
    /// <summary>1: a color as a brush; 2: what a handle stands for; 3: a text; 0: none.</summary>
    public int Kind, Length;
    /// <summary>The color, the handle, or the address of the text.</summary>
    public ulong Value;
}

/// <summary>The values of properties where FerroUI keeps them: an object has eight slots, each with the number of its property. Reading
/// one takes no call and no copy.</summary>
public static unsafe partial class FerroSlots
{
    /// <summary>The kind of the values that are objects of .NET: FerroUI has the place of one (<see cref="FerroHeld"/>).</summary>
    public const uint Object = 13;
    /// <summary>The kind of the values that are elements both sides know, as the child of a decorator.</summary>
    public const uint Element = 16;

    [StructLayout(LayoutKind.Sequential)]
    private struct Layout { public uint Payloads, Ids, Meta, Presence, Generation, Slots, ArenaBit, Rare, State, HigherBit, InitCount; }

    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_store_layout")] private static partial Layout StoreLayout();
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_slot_property")] [return: MarshalAs(UnmanagedType.U1)]
    private static partial bool SlotProperty(byte* owner, int ownerLength, byte* name, int nameLength, FerroSlotProperty* property);

    /// <summary>The address of the object a handle stands for. It stays the same as long as the handle is held.</summary>
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_object_address")] public static partial nint AddressOf(ulong handle);
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_slot_write")]
    public static partial int Write(nint target, nint property, uint kind, void* value, [MarshalAs(UnmanagedType.U1)] bool current);
    /// <summary>The value of a property whatever gives it.</summary>
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_slot_read")] public static partial int Read(nint target, nint property, uint kind, void* value);
    /// <summary>Writes an object of .NET and what it is in FerroUI, for nobody in .NET hears the change (<c>slots.rs</c>).</summary>
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_slot_write_both")]
    public static partial int WriteBoth(nint target, nint property, FerroObjectForm* value, FerroCounterpart* own, [MarshalAs(UnmanagedType.U1)] bool current);
    /// <summary>1 for a property of FerroUI with brushes, 3 for one with texts, 0 for another one.</summary>
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_counterpart_kind")] public static partial int CounterpartKind(nint property);
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_slot_clear")] public static partial int Clear(nint target, nint property);

    /// <summary>Names a property by its number in .NET, which is told its changes from then on.</summary>
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_store_name")] public static partial void Name(nint property, int number);
    /// <summary>Gives a property a value at a priority: the number of what holds it until <see cref="End"/>.</summary>
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_store_set")] public static partial long Set(nint target, nint property, uint kind, void* value, int priority);
    /// <summary>Opens a source of values of a property.</summary>
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_store_open")] public static partial long Open(nint target, nint property, uint kind, int priority);
    /// <summary>The next value of a source: 0 for none, 1 to leave it, 2 for the value, 3 when there are no more.</summary>
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_store_next")] public static partial int Next(long source, int state, void* value);
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_store_end")] public static partial int End(long source);
    /// <summary>The value below an animation, where there is one.</summary>
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_store_base")] [return: MarshalAs(UnmanagedType.U1)]
    public static partial bool Base(nint target, nint property, uint kind, void* value);
    /// <summary>The priority of a value in 8 bits, 256 for an animated one, 512 for one that is set.</summary>
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_store_state")] public static partial int State(nint target, nint property);
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_store_coerce")] public static partial int CoerceValue(nint target, nint property);
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_store_inherit")] public static partial int Inherit(nint target, nint parent);
    /// <summary>Has FerroUI ask .NET what each value of a property is coerced to, for the objects of a class.</summary>
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_property_coerce")] [return: MarshalAs(UnmanagedType.U1)]
    public static partial bool Coerces(nint property, nint type, uint kind, int number);

    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_property")] [return: MarshalAs(UnmanagedType.U1)]
    private static partial bool Register(byte* name, int length, nint owner, uint kind, void* value, uint flags, FerroSlotProperty* property);
    /// <summary>Gives the objects of a class another default for a property.</summary>
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_property_default")] [return: MarshalAs(UnmanagedType.U1)]
    public static partial bool SetDefault(nint property, nint type, uint kind, void* value);

    /// <summary>Registers a property of .NET in FerroUI.</summary>
    public static FerroSlotProperty Register(string name, nint owner, uint kind, void* value, bool inherits, bool isDataContext = false)
    {
        FerroSlotProperty property = default;
        var text = Encoding.UTF8.GetBytes(name);
        fixed (byte* bytes = text) return Register(bytes, text.Length, owner, kind, value, (inherits ? 1u : 0) | (isDataContext ? 2u : 0), &property) ? property : default;
    }

    private static readonly Layout s_layout = Load();
    private static readonly nint s_presence = (nint)s_layout.Presence, s_ids = (nint)s_layout.Ids, s_meta = (nint)s_layout.Meta, s_payloads = (nint)s_layout.Payloads, s_rare = (nint)s_layout.Rare;
    private static readonly ushort s_arena = (ushort)s_layout.ArenaBit;
    // Here and not beside their use: the fields of a class get their values in the order of one file after the other.
    private static readonly nint s_state = (nint)s_layout.State, s_generation = (nint)s_layout.Generation, s_initCount = (nint)s_layout.InitCount;
    private static readonly ulong s_higher = 1UL << (int)s_layout.HigherBit;

    /// <summary>How many times the initialization of an element has begun and not ended, where FerroUI counts it.</summary>
    public static ref int InitCount(nint element) => ref *(int*)(element + s_initCount);

    private static Layout Load()
    {
        FerroNative.EnsureLoaded();
        var layout = StoreLayout();
        return layout.Slots == 8 ? layout : throw new InvalidOperationException("The library of FerroUI keeps its values in another way.");
    }

    /// <summary>What the library says of the property of a class, or the kind 0.</summary>
    public static FerroSlotProperty Property(string owner, string name)
    {
        FerroSlotProperty property = default;
        Span<byte> first = stackalloc byte[128], second = stackalloc byte[128];
        if (owner.Length + name.Length > 120) return default;
        fixed (byte* one = first, two = second)
            return SlotProperty(one, Encoding.UTF8.GetBytes(owner, first), two, Encoding.UTF8.GetBytes(name, second), &property) ? property : default;
    }

    /// <summary>Whether an object may have a value of its own for a property: where not, nothing has to be asked.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static bool MayHave(nint target, uint id) => (*(ulong*)((byte*)target + s_presence) & 1UL << (int)(id & 63)) != 0;

    /// <summary>The address of the value an object has for a property, or null. <paramref name="elsewhere"/>: it may have one that is in no slot.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static byte* Find(nint target, uint id, out bool elsewhere)
    {
        var store = (byte*)target;
        elsewhere = false;
        if ((*(ulong*)(store + s_presence) & 1UL << (int)(id & 63)) == 0) return null;
        uint hits = Vector128.Equals(Vector128.Load((ushort*)(store + s_ids)), Vector128.Create((ushort)id)).ExtractMostSignificantBits();
        if (hits == 0)
        {
            elsewhere = *(nint*)(store + s_rare) != 0;
            return null;
        }
        int slot = BitOperations.TrailingZeroCount(hits);
        byte* payload = store + s_payloads + slot * 8;
        return (*(ushort*)(store + s_meta + slot * 2) & s_arena) != 0 ? *(byte**)payload : payload;
    }
}
