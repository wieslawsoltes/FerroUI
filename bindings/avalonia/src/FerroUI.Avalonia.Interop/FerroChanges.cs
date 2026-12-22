namespace FerroUI.Avalonia.Interop;

public partial struct FerroRecord
{
    /// <summary>Whether FerroUI may hear a property at once, and whether somebody in .NET does: a mark for the lower part of the ID and one for the
    /// upper part are both set.</summary>
    public readonly bool IsWatched(uint id) => (Watch >> (int)id & WatchHigh >> (int)(id >> 6) & 1) != 0;
    public readonly bool IsHeard(uint id) => (Heard >> (int)id & HeardHigh >> (int)(id >> 6) & 1) != 0;
}

/// <summary>Notes what the values .NET writes have an effect on: FerroUI takes the notes in bulk before anything looks at a layout or a drawing
/// (<c>changes.rs</c>).</summary>
public static unsafe class FerroChanges
{
    private static Changes* s_list;

    /// <summary>Apart, so that no call of the others has to look whether this class has started.</summary>
    private static class Hearing { internal static readonly uint* Version = FerroImports.HearingVersion(); }

    /// <summary>Changes with every answer of <see cref="FerroImports.Quiet"/>.</summary>
    public static uint Version => *Hearing.Version;

    /// <summary>The objects whose changes FerroUI has not taken yet.</summary>
    public static int Waiting => s_list != null ? (int)s_list->Count : 0;

    /// <summary>The number of the class of an object with a record, 0 without one.</summary>
    public static int ClassOf(nint record) => record != 0 ? ((FerroRecord*)record)->Class : 0;

    /// <summary>Notes the effects of a write, and the number of a property of FerroUI above them (<c>Record::dirty</c>).</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void Note(FerroRecord* record, uint effects)
    {
        if (record->Dirty == 0 && effects != 0) Add(record, effects);
        else record->Dirty |= effects;
    }

    private static void Add(FerroRecord* record, uint effects)
    {
        var list = s_list;
        if (list == null) s_list = list = FerroImports.Changes();
        // Room first: a record that is marked is in the list. Who hears of the changes taken here may note this one too.
        if (list->Count == list->Capacity) FerroNative.Check(FerroImports.ChangesTake());
        uint before = record->Dirty;
        record->Dirty = before | effects;
        if (before != 0) return;
        ((FerroRecord**)(list + 1))[list->Count++] = record;
        if (list->Count == 1) FerroNative.Check(FerroImports.ChangesWait());
    }

    /// <summary>Whether a text has room among those that wait; where not, FerroUI takes them, and this one goes with a call.</summary>
    public static bool HasRoom(int length)
    {
        if (s_list == null) s_list = FerroImports.Changes();
        if (length <= s_list->TextRoom - s_list->TextCount) return true;
        FerroNative.Check(FerroImports.ChangesTake());
        return false;
    }

    /// <summary>Lets a text wait for the property of FerroUI beside the one it is the value of: what goes beside the object (<c>Place</c> in
    /// <c>managed_object.rs</c>). There is room for it (<see cref="HasRoom"/>).</summary>
    public static ulong Text(string text)
    {
        var list = s_list;
        uint at = list->TextCount;
        text.CopyTo(new Span<char>(list->Texts + at, text.Length));
        list->TextCount = at + (uint)text.Length;
        return (ulong)list->TextTime << 34 | 1UL << 33 | (uint)text.Length << 16 | at;
    }

    /// <summary>Has FerroUI take the notes: before every call that may look at what they are about.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void TakeIfPending()
    {
        if (s_list != null && s_list->Count != 0) FerroNative.Check(FerroImports.ChangesTake());
    }
}
