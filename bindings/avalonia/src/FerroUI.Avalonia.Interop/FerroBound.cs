using FerroAbi = FerroUI.Abi.FerroUI_Avalonia_Interop.FerroAbi;

namespace FerroUI.Avalonia.Interop;

/// <summary>What the generated calls of the C ABI share: the table of the functions, the failures, and texts.</summary>
public static unsafe class FerroBound
{
    /// <summary>The functions the generated code calls, in its order. The library has those of its own version only.</summary>
    public static nint* Table(ulong fingerprint)
    {
        FerroNative.EnsureLoaded();
        var table = FerroImports.Bound(fingerprint);
        return table != null ? table : throw new InvalidOperationException("The library of FerroUI is not the one FerroUI.Avalonia was generated for.");
    }

    public static void Throw(int status) => FerroNative.Check(status);
    /// <summary>A text that cannot be read is an error of its format. One that says what cannot be is one of the argument.</summary>
    public static void ThrowFormat(int status) => Throw(status, status == (int)FerroStatus.InvalidArgument ? static message => new ArgumentException(message) : static message => new FormatException(message));
    public static void ThrowArgument(int status) => Throw(status, static message => new ArgumentException(message));
    public static void ThrowData(int status) => Throw(status, static message => new System.IO.InvalidDataException(message));
    /// <summary>What an object refuses to do in the state it is in.</summary>
    public static void ThrowOperation(int status) => Throw(status, static message => new InvalidOperationException(message));

    private static void Throw(int status, Func<string, Exception> make)
    {
        if (status != 0 && FerroNative.Failure(status) is { } failure) throw make(failure.Message);
    }

    /// <summary>The culture a text is written in, for one call, or 0 for the one of FerroUI.</summary>
    public static ulong Culture(IFormatProvider? provider) => FerroCulture.Of(provider);

    /// <summary>A text as FerroUI reads it: in the room given, or in one of its own when it is longer.</summary>
    public static ReadOnlySpan<byte> Utf8(ReadOnlySpan<char> text, Span<byte> room, out long length)
    {
        if (text.Length * 3 >= room.Length) room = new byte[Encoding.UTF8.GetMaxByteCount(text.Length) + 1];
        length = Encoding.UTF8.GetBytes(text, room);
        room[(int)length] = 0;
        return room;
    }

    /// <summary>Texts as one, with a zero between them, and back.</summary>
    public static string Joined(Dictionary<string, string> texts) => string.Join('\0', texts.Select(static one => one.Key + '\0' + one.Value));
    public static string[] Split(string texts) => texts.Length == 0 ? [] : texts.Split('\0');
    public static Dictionary<string, string> Pairs(string texts) => Split(texts).Chunk(2).ToDictionary(static one => one[0], static one => one[1]);

    /// <summary>The room for a list or a text FerroUI writes. It grows when the number of the items says so.</summary>
    public ref struct List<T>(T* room, long size) where T : unmanaged
    {
        private void* _own;
        private long _count;
        public T* Room = room;
        public long Size = size;
        public long* Count => (long*)Unsafe.AsPointer(ref _count);

        /// <summary>Whether to call again: the items did not fit. There is room for the end of a text too.</summary>
        public bool Grow(int status)
        {
            if (status != (int)FerroStatus.BufferTooSmall) return false;
            NativeMemory.Free(_own);
            Size = _count + 1;
            Room = (T*)(_own = NativeMemory.Alloc((nuint)Size, (nuint)sizeof(T)));
            return true;
        }

        public T[] Take() => Take(static items => items.ToArray());
        public string TakeText() => Take(static items => Encoding.UTF8.GetString(MemoryMarshal.AsBytes(items)));

        public TItem[] Take<TItem>(Func<T, TItem> make)
        {
            var items = new TItem[_count];
            for (int i = 0; i < items.Length; i++) items[i] = make(Room[i]);
            NativeMemory.Free(_own);
            return items;
        }

        private readonly TResult Take<TResult>(Func<ReadOnlySpan<T>, TResult> read)
        {
            var result = read(new(Room, (int)_count));
            NativeMemory.Free(_own);
            return result;
        }
    }

    /// <summary>The address behind a handle, which is released.</summary>
    public static Uri? AddressOf(ulong handle)
    {
        if (handle == 0) return null;
        using var address = new Temporary(handle, null);
        byte* room = stackalloc byte[256];
        var text = new List<byte>(room, 256);
        int status;
        do status = FerroAbi.ferro_uri_ref_to_string(handle, text.Room, text.Size, text.Count); while (text.Grow(status));
        FerroAbi.Check(status);
        return new Uri(text.TakeText(), UriKind.RelativeOrAbsolute);
    }

    public static T NotNull<T>(T value, [CallerArgumentExpression(nameof(value))] string? name = null) where T : class => value ?? throw new ArgumentNullException(name);

    /// <summary>The handle of an object that has an interface FerroUI has the objects of.</summary>
    public static ulong HandleOf(object value, [CallerArgumentExpression(nameof(value))] string? name = null)
        => NotNull(value, name) is IFerroOwned owned ? owned.FerroHandle : throw new NotSupportedException($"FerroUI has no object for a {value.GetType()} of an application.");

    /// <summary>The items of a list in a row: where they lie, or copied when the list does not say.</summary>
    public static ReadOnlySpan<T> Items<T>(IEnumerable<T> items) => items switch
    {
        null => throw new ArgumentNullException(nameof(items)),
        T[] array => array,
        System.Collections.Generic.List<T> list => CollectionsMarshal.AsSpan(list),
        _ => items.ToArray(),
    };

    /// <summary>An object of FerroUI for as long as a call takes, with what it was made from.</summary>
    public readonly struct Temporary(ulong handle, object? made) : IDisposable
    {
        public ulong Handle { get; } = handle;

        public void Dispose()
        {
            if (Handle != 0) _ = FerroAbi.ferro_opaque_release(Handle);
            GC.KeepAlive(made);
        }
    }

    /// <summary>The one of the given values that a result is, when it is one.</summary>
    public static T? Same<T>(T? made, params ReadOnlySpan<T?> given) where T : class
    {
        if (made is null) return null;
        foreach (var one in given) if (made.Equals(one)) return one;
        return made;
    }
}

public unsafe partial struct FerroSlice : IDisposable
{
    /// <summary>Copies the items, and gives the sequence back.</summary>
    public readonly T[] Take<T>() where T : unmanaged
    {
        var items = new ReadOnlySpan<T>(Data, (int)Count).ToArray();
        Dispose();
        return items;
    }

    public readonly string TakeText() => Encoding.UTF8.GetString(Take<byte>());
    public readonly void Dispose() { if (Token != 0) FerroAbi.Check(FerroAbi.ferro_slice_release(Token)); }
}

/// <summary>Owns a handle of FerroUI for an object or a value of .NET. It is an object of its own because a finalizer keeps
/// everything its object refers to for one more collection, and because a struct has none.</summary>
public sealed class FerroOwned(ulong handle)
{
    /// <summary>A bit that is in no handle: no table has so many places. With it here a record names the handle that is not drawn yet.</summary>
    private const ulong InRecord = 1UL << 31;
    /// <summary>Another one: nobody has the handle any more but that record, and it is released when that is drawn.</summary>
    private const ulong IsLast = 1UL << 30;
    private object?[]? _kept;
    private ulong _handle = handle;

    /// <summary>The handle, to call FerroUI with. What was recorded with it is drawn before that, as the call may change it.</summary>
    public ulong Handle => (int)_handle >= 0 ? _handle : AfterDrawing();

    private ulong AfterDrawing()
    {
        if ((_handle & IsLast) != 0) return 0;
        // No other thread takes part in the drawing.
        if (FerroNative.IsUiThread) FerroSharedRing.FlushIfPending();
        return _handle & ~InRecord;
    }

    /// <summary>The handle for a record. <paramref name="kept"/> has this until it is drawn.</summary>
    public ulong ForRecord(List<object?> kept)
    {
        if ((_handle & IsLast) != 0) return 0;
        kept.Add(this);
        ulong handle = _handle & ~InRecord;
        if (handle != 0) _handle = handle | InRecord;
        return handle;
    }

    internal void IsDrawn()
    {
        bool isLast = (_handle & IsLast) != 0;
        _handle &= ~(InRecord | IsLast);
        if (isLast) Release();
    }

    /// <summary>What was made of a value FerroUI keeps and does not change.</summary>
    public object? Kept(int place) => _kept is { } kept && place < kept.Length ? kept[place] : null;

    public T Keep<T>(int place, T value)
    {
        if (_kept is null || place >= _kept.Length) Array.Resize(ref _kept, place + 1);
        _kept[place] = value;
        return value;
    }

    /// <summary>The value is another one now.</summary>
    public void Forget() => _kept = null;

    /// <summary>Releases the handle, now or as soon as what was recorded with it is drawn; there is none after this.</summary>
    public void Release()
    {
        if ((int)_handle < 0) { _handle |= IsLast; return; }
        GC.SuppressFinalize(this);
        FerroHandleRegistry.ScheduleRelease(_handle);
        _handle = 0;
    }

    /// <summary>Runs what FerroUI gave for later. Who has it can run it again.</summary>
    public void Run() { FerroCalls.Run(Handle); GC.KeepAlive(this); }

    ~FerroOwned() => FerroHandleRegistry.ScheduleRelease(_handle & ~(InRecord | IsLast));
}
