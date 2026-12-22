namespace FerroUI.Avalonia.Interop;

/// <summary>One that keeps objects of .NET which are values in FerroUI.</summary>
public interface IFerroHolder
{
    ref FerroHeld Held { get; }

    /// <summary>The entry of the class of the object (<see cref="FerroClass"/>), for one a program has in use only where it makes objects of it.</summary>
    Type? ClassEntry => null;
}

/// <summary>What FerroUI has of an object of .NET (<c>Form</c> in <c>managed_object.rs</c>): the weak handle of the one that keeps it with the
/// place there, and a serial that tells it from what has the place later. The number 0 is no object.</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly struct FerroObjectForm(ulong number, ulong serial)
{
    private const int PlaceBits = 16;
    public readonly ulong Number = number, Serial = serial;

    internal static FerroObjectForm Of(nint holder, int place, ulong serial) => new((ulong)holder << PlaceBits | (uint)place, serial);
    internal nint Holder => (nint)(Number >> PlaceBits);
    internal int Place => (ushort)Number;
}

/// <summary>The objects of .NET somebody keeps for FerroUI. The collector sees them here: FerroUI keeps nothing of .NET alive. FerroUI counts its
/// copies of a value and says when it has none any more; then the place is emptied.</summary>
public unsafe struct FerroHeld
{
    private static ulong s_serial;
    /// <summary>The objects with their serials; 0 for a free place.</summary>
    private Place[]? _places;

    /// <summary>A type of its own: the code of tuples and of the generic methods of arrays would be compiled at every start.</summary>
    private struct Place(object? value, ulong serial)
    {
        public readonly object? Value = value;
        public readonly ulong Serial = serial;
    }

    /// <summary>Keeps an object until FerroUI has no copy of it. <paramref name="holder"/> is the weak handle of the one that keeps it.</summary>
    public FerroObjectForm Keep(object? value, nint holder)
    {
        FerroFreed.Take();
        var places = _places ??= new Place[2];
        int at = 0;
        while (at < places.Length && places[at].Serial != 0) at++;
        if (at == places.Length)
        {
            if (at >= ushort.MaxValue / 2) throw new InvalidOperationException("An object has too many values that are objects.");
            Array.Copy(places, _places = new Place[at * 2], at);
        }
        _places[at] = new(value, ++s_serial);
        return FerroObjectForm.Of(holder, at + 1, s_serial);
    }

    /// <summary>Puts another object where the one of a form in a place of FerroUI is, when that is one of these: the form has the serial of the new one then, and the
    /// place what waits <paramref name="beside"/> the object (<c>Place</c> in <c>managed_object.rs</c>).</summary>
    public readonly bool Replace(FerroObjectForm* form, object value, nint self, ulong beside)
    {
        if (form->Holder != self || _places is not { } places || form->Place > places.Length || places[form->Place - 1].Serial != form->Serial) return false;
        places[form->Place - 1] = new(value, ++s_serial);
        *form = new(form->Number, s_serial);
        ((ulong*)form)[3] = beside;
        return true;
    }

    /// <summary>The object of a form: one of <paramref name="self"/>, which is the weak handle of the one that has these, or of another.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public readonly object? Read(in FerroObjectForm form, nint self)
        => form.Number == 0 ? null : form.Holder == self ? At(form) : GCHandle.FromIntPtr(form.Holder).Target is IFerroHolder holder ? holder.Held.At(form) : null;

    /// <summary>The one that keeps the object of a form.</summary>
    public static object? HolderOf(in FerroObjectForm form) => form.Number == 0 ? null : GCHandle.FromIntPtr(form.Holder).Target;

    private readonly object? At(in FerroObjectForm form) => _places is { } places && form.Place <= places.Length && places[form.Place - 1].Serial == form.Serial ? places[form.Place - 1].Value : null;

    /// <summary>The object of a type that came last among those <paramref name="wanted"/> takes.</summary>
    public readonly T? Last<T>(Func<T, bool> wanted) where T : class
    {
        T? last = null;
        ulong serial = 0;
        foreach (var place in _places ?? new Place[0])
            if (place.Serial > serial && place.Value is T known && wanted(known)) (last, serial) = (known, place.Serial);
        return last;
    }

    public readonly void Empty(in FerroObjectForm form)
    {
        if (form.Place != 0 && _places is { } places && form.Place <= places.Length && places[form.Place - 1].Serial == form.Serial) places[form.Place - 1] = default;
    }
}

/// <summary>The objects FerroUI has let go of, in its memory.</summary>
public static unsafe class FerroFreed
{
    [ThreadStatic] private static Freed* t_list;
    /// <summary>How many there are on all threads: none most of the time, which this finds without a look at the thread.</summary>
    private static uint* s_count;

    /// <summary>Empties the places of what FerroUI has no copy of any more.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void Take()
    {
        if (s_count == null || *s_count != 0) TakeAll();
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static void TakeAll()
    {
        if (t_list == null) { FerroNative.EnsureLoaded(); t_list = FerroImports.Freed(); }
        if (s_count == null) s_count = FerroImports.FreedCount();
        System.Threading.Interlocked.Add(ref *s_count, 0u - t_list->Count);
        // Emptying a place runs no code of anybody, so nothing is added meanwhile.
        for (uint i = 0; i < t_list->Count; i++)
        {
            ref var form = ref t_list->Forms[i];
            if (GCHandle.FromIntPtr(form.Holder).Target is IFerroHolder holder) holder.Held.Empty(in form);
        }
        t_list->Count = 0;
    }
}
