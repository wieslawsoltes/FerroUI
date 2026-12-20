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
    /// <summary>The objects with what each is kept for: a property or a source of values; 0 for none, <see cref="Empty"/> for a free place.</summary>
    private (object? Value, int Key)[]? _places;
    private const int Empty = int.MaxValue;

    /// <summary>Keeps an object for <paramref name="key"/> and gives its place, which is never 0.</summary>
    public int Keep(object? value, int key)
    {
        var places = _places ??= [(null, Empty), (null, Empty)];
        int at = 0;
        while (at < places.Length && places[at].Key != Empty) at++;
        if (at == places.Length)
        {
            if (at >= ushort.MaxValue) throw new InvalidOperationException("An object has too many values that are objects.");
            Array.Resize(ref _places, at * 2);
            places = _places;
            for (int i = at; i < places.Length; i++) places[i].Key = Empty;
        }
        places[at] = (value, key);
        return at + 1;
    }

    /// <summary>Keeps an object instead of the one before, whose place is <paramref name="before"/>: it is freed once FerroUI has the new one.</summary>
    public int Replace(int key, object? value, out int before)
    {
        before = Find(key);
        if (before != 0) _places![before - 1].Key = 0;
        return Keep(value, key);
    }

    /// <summary>The place of what is kept for <paramref name="key"/>, or 0.</summary>
    public readonly int Find(int key)
    {
        if (_places is { } places)
            for (int i = 0; i < places.Length; i++)
                if (places[i].Key == key) return i + 1;
        return 0;
    }

    public readonly void Rename(int key, int other)
    {
        if (Find(key) is not 0 and var place) _places![place - 1].Key = other;
    }

    /// <summary>Frees a place; 0 is none.</summary>
    public readonly void Free(int place)
    {
        if (place != 0) _places![place - 1] = (null, Empty);
    }

    public readonly object? this[int place] => _places![place - 1].Value;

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
