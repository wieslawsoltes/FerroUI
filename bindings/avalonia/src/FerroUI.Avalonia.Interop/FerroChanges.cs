namespace FerroUI.Avalonia.Interop;

public partial struct FerroRecord
{
    /// <summary>Whether FerroUI may hear a property at once, and whether somebody in .NET does: a mark for the lower part of the ID and one for the
    /// upper part are both set.</summary>
    public readonly bool IsWatched(uint id) => (Watch >> (int)id & WatchHigh >> (int)(id >> 6) & 1) != 0;
    public readonly bool IsHeard(uint id) => (Heard >> (int)id & HeardHigh >> (int)(id >> 6) & 1) != 0;
}

/// <summary>The object of FerroUI for one of .NET, its record and its handle.</summary>
[StructLayout(LayoutKind.Sequential)]
public struct FerroMade
{
    public nint Object;
    public nint Record;
    public ulong Handle;
}

/// <summary>Notes what the values .NET writes have an effect on: FerroUI takes the notes in bulk before anything looks at a layout or a drawing
/// (<c>changes.rs</c>).</summary>
public static unsafe class FerroChanges
{
    private static Changes* s_list;
    private static readonly uint* s_version = FerroImports.HearingVersion();

    /// <summary>Changes with every answer of <see cref="FerroImports.Quiet"/>.</summary>
    public static uint Version => *s_version;

    /// <summary>The objects whose changes FerroUI has not taken yet.</summary>
    public static int Waiting => s_list != null ? (int)s_list->Count : 0;

    /// <summary>The number of the class of an object with a record, 0 without one.</summary>
    public static int ClassOf(nint record) => record != 0 ? ((FerroRecord*)record)->Class : 0;

    /// <summary>Notes the effects of a write.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void Note(FerroRecord* record, uint effects)
    {
        uint before = record->Dirty;
        if (before == 0 && effects != 0) Add(record, effects);
        else record->Dirty = before | effects;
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

    /// <summary>Has FerroUI take the notes: before every call that may look at what they are about.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void TakeIfPending()
    {
        if (s_list != null && s_list->Count != 0) FerroNative.Check(FerroImports.ChangesTake());
    }
}
