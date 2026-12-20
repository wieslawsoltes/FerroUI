using System;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace FerroUI.Avalonia.Interop;

/// <summary>One that keeps objects of .NET which are values in FerroUI.</summary>
public interface IFerroHolder
{
    ref FerroHeld Held { get; }
}

/// <summary>The objects of .NET somebody keeps for FerroUI, which has the numbers of their places (<c>managed_object.rs</c>). The collector
/// sees them here: FerroUI keeps nothing of .NET alive.</summary>
public struct FerroHeld
{
    private const int PlaceBits = 16;
    private static readonly object s_free = new();
    private object?[]? _places;

    /// <summary>Keeps an object and gives its place, which is never 0.</summary>
    public int Keep(object? value)
    {
        var places = _places ??= [s_free, s_free];
        int at = Array.IndexOf(places, s_free);
        if (at < 0)
        {
            at = places.Length;
            if (at >= ushort.MaxValue) throw new InvalidOperationException("An object has too many values that are objects.");
            Array.Resize(ref _places, at * 2);
            _places.AsSpan(at).Fill(s_free);
            places = _places;
        }
        places[at] = value;
        return at + 1;
    }

    public readonly void Free(int place) => _places![place - 1] = s_free;
    public readonly object? this[int place] => _places![place - 1];

    /// <summary>The number FerroUI has for a place; <paramref name="holder"/> is the weak handle of the one that keeps the object, 0 for the
    /// object whose value it is.</summary>
    public static ulong Number(nint holder, int place) => (ulong)holder << PlaceBits | (uint)place;

    /// <summary>The place a number stands for when <paramref name="self"/> keeps the object, else 0.</summary>
    public static int OwnPlace(ulong number, nint self) => number >> PlaceBits is var holder && (holder == 0 || holder == (ulong)self) ? (ushort)number : 0;

    /// <summary>The object a number stands for, as one of <paramref name="self"/> or of another holder.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public readonly object? Read(ulong number, nint self)
        => OwnPlace(number, self) is not 0 and var place ? this[place] : (ushort)number == 0 ? null : Of(number);

    private static object? Of(ulong number)
        => GCHandle.FromIntPtr((nint)(number >> PlaceBits)).Target is IFerroHolder holder ? holder.Held[(ushort)number] : null;
}
