namespace FerroUI.Avalonia.Interop;

/// <summary>A tree of elements as records in the memory of .NET, which FerroUI makes the content of an element of with one call (`frame.rs`).</summary>
public sealed unsafe partial class FerroSharedFrameBuffer(int initialCapacity = 16384)
{
    private long[] _records = new long[Math.Max(512, (initialCapacity + 7) / sizeof(long))];
    private int _length;

    public int ByteLength => _length * sizeof(long);

    public void Reset() => _length = 0;

    /// <summary>Begins a record with some words, and returns the first of them.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private ref long Record(uint what, int words)
    {
        int at = _length;
        _length = at + 1 + words;
        if (_length > _records.Length) Array.Resize(ref _records, Math.Max(_length, _records.Length * 2));
        ref long record = ref Unsafe.Add(ref MemoryMarshal.GetArrayDataReference(_records), at);
        record = what | (long)((1 + words) * sizeof(long)) << 32;
        return ref Unsafe.Add(ref record, 1);
    }

    /// <summary>Sets a text property of the open element.</summary>
    public void Text16(long property, string? text)
    {
        var bytes = MemoryMarshal.AsBytes(text.AsSpan());
        int words = (bytes.Length + sizeof(long) - 1) / sizeof(long);
        ref long record = ref Record(OpText16, 2 + words);
        record = property;
        Unsafe.Add(ref record, 1) = bytes.Length / sizeof(char);
        // The text may end within the last word.
        if (words != 0) Unsafe.Add(ref record, 1 + words) = 0;
        bytes.CopyTo(MemoryMarshal.CreateSpan(ref Unsafe.As<long, byte>(ref Unsafe.Add(ref record, 2)), bytes.Length));
    }

    public void Commit(ulong root)
    {
        int status;
        fixed (long* records = _records) status = FerroNative.Api->FrameCommitBytes(root, (byte*)records, ByteLength);
        _length = 0;
        FerroNative.Check(status);
    }
}

/// <summary>The events of FerroUI by the number of who hears them: one function takes all of them, and none needs a handle of its own.</summary>
public static unsafe partial class FerroDispatcher
{
    private static readonly ConcurrentDictionary<long, Action<ulong, long>> s_handlers = new();
    private static long s_last;

    private static void Raise(long number, ulong sender, long value)
    {
        if (s_handlers.TryGetValue(number, out var handler)) handler(sender, value);
    }

    public static FerroEventSubscription Subscribe(ulong handle, long eventId, Action<ulong, long> handler)
    {
        FerroNative.EnsureUiInitialized();
        long number = Interlocked.Increment(ref s_last);
        s_handlers[number] = handler;
        long subscription = FerroNative.Api->SubscribeDispatch(handle, eventId, number);
        if (subscription > 0) return new(subscription, number);
        s_handlers.TryRemove(number, out _);
        throw FerroNative.Failure((int)subscription)!;
    }

    /// <summary>Ends a subscription, once. Any thread: the handler hears nothing more from now on.</summary>
    internal static void Unsubscribe(long subscription, long number)
    {
        if (!s_handlers.TryRemove(number, out _)) return;
        if (FerroNative.IsUiThread) FerroNative.Api->Unsubscribe(subscription);
        else FerroNative.PostToUiThread(() => FerroNative.Api->Unsubscribe(subscription));
    }
}

public readonly struct FerroEventSubscription(long subscription, long number) : IDisposable
{
    public void Dispose() => FerroDispatcher.Unsubscribe(subscription, number);
}
