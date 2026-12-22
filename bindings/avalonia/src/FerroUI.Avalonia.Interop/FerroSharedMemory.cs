namespace FerroUI.Avalonia.Interop;

/// <summary>The signals in shared memory (`signals.rs`): a write is a store in a slot, and <see cref="Apply"/> gives all that were written to the
/// properties they are bound to.</summary>
public sealed unsafe partial class FerroSharedSignals
{
    private static FerroSharedSignals? s_instance;
    private readonly FerroSignalTableNative* _table;

    private FerroSharedSignals(long capacity)
    {
        FerroNative.EnsureUiInitialized();
        _table = FerroNative.Api->SignalTable(capacity);
        if (_table == null) FerroNative.Check((int)FerroStatus.Error);
    }

    public static FerroSharedSignals GetOrInit(long capacity = 4096) => s_instance ??= new(capacity);

    /// <summary>A slot whose value goes to a property of an element with <see cref="Apply"/>.</summary>
    public static FerroSignal<T> Bind<T>(ulong handle, long propertyId) where T : unmanaged
    {
        var signals = GetOrInit();
        long slot = signals.NewSlot((int)(typeof(T) == typeof(double) ? FerroSignalKind.F64 : typeof(T) == typeof(bool) ? FerroSignalKind.Bool : FerroSignalKind.I64));
        return new(signals, slot, signals.BindProperty(slot, handle, propertyId));
    }

    /// <summary>The value, and then the mark that it is another one. Any thread.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    internal void Write(long slot, ulong bits)
    {
        Volatile.Write(ref _table->Values[slot], bits);
        Interlocked.Or(ref _table->Dirty[slot >> 6], 1UL << (int)slot);
    }
}

/// <summary>A slot of the shared signals that is bound to a property.</summary>
public readonly struct FerroSignal<T>(FerroSharedSignals signals, long slot, long binding) : IDisposable where T : unmanaged
{
    /// <summary>A number of four bytes is one with a sign.</summary>
    public void Write(T value) => signals.Write(slot, Unsafe.SizeOf<T>() switch { 8 => Unsafe.BitCast<T, ulong>(value), 4 => (ulong)Unsafe.BitCast<T, int>(value), _ => Unsafe.BitCast<T, byte>(value) });

    public long Apply() => signals.Apply();

    public void Dispose()
    {
        signals.Unbind(binding);
        signals.FreeSlot(slot);
    }
}

/// <summary>What a drawing draws, as records in shared memory (`FerroDrawRecord`), with what they name: that lives until FerroUI has drawn them.</summary>
public abstract unsafe class FerroRecords
{
    /// <summary>The bytes of the largest record: that of a rounded rectangle has 168.</summary>
    private const uint Largest = 256;
    private int _drawn;
    public List<object?> Kept { get; } = [];

    /// <summary>Has FerroUI draw what waits.</summary>
    protected abstract void Draw();

    /// <summary>Writes a record where the last one ended, and has all of them drawn where there is no room for another: what that names is looked up before it is written.</summary>
    protected void Add(byte* memory, uint capacity, uint* end, ushort what, long drawing, ulong known, in FerroPaint fill, in FerroStroke stroke, ReadOnlySpan<double> numbers)
    {
        uint size = (uint)(sizeof(FerroDrawRecord) + numbers.Length * sizeof(double));
        if (size > Largest) throw new InvalidOperationException($"A record of a drawing has {size} bytes.");
        var record = (FerroDrawRecord*)(memory + *end);
        *record = new() { Header = (ulong)FerroRingOp.Draw | (ulong)what << 16 | (ulong)size << 32, Token = drawing, Object = known, Fill = fill, Stroke = stroke };
        numbers.CopyTo(new Span<double>(record + 1, numbers.Length));
        Volatile.Write(ref *end, *end + size);
        if (capacity - *end < Largest) Flush();
    }

    /// <summary>Draws all that waits. What draws may call .NET, which records again: that lets go of its own objects only.</summary>
    public void Flush()
    {
        int from = _drawn;
        _drawn = Kept.Count;
        Draw();
        foreach (var known in CollectionsMarshal.AsSpan(Kept)[from..]) (known as FerroOwned)?.IsDrawn();
        Kept.RemoveRange(from, Kept.Count - from);
        _drawn = from;
    }
}

/// <summary>The ring in shared memory for what a drawing on the UI thread draws (`ring.rs`): FerroUI draws all of its records with one call. Everything else goes to
/// FerroUI at once: a value is a store in the object itself (<see cref="FerroSlots"/>).</summary>
public sealed unsafe class FerroSharedRing : FerroRecords
{
    private static FerroSharedRing? s_instance;
    /// <summary>Where the next record goes is in it too: 0 when none waits. FerroUI reads all of them at once, and .NET writes the next ones from the start.</summary>
    private readonly FerroAvaloniaRingNative* _ring;

    private FerroSharedRing(uint capacity)
    {
        _ring = FerroNative.Api->RingInit(capacity);
        if (_ring == null) FerroNative.Check((int)FerroStatus.Error);
    }

    public static FerroSharedRing GetOrInit(uint capacityBytes = 512 * 1024) => s_instance ??= new(capacityBytes);

    public ulong AppliedCount => Volatile.Read(ref *_ring->AppliedCount);
    public ulong ErrorCount => Volatile.Read(ref *_ring->ErrorCount);

    /// <summary>Draws what waits in the ring, and has what .NET wrote take its effects. Only a drawing needs the first; everybody else has
    /// <see cref="FerroChanges.TakeIfPending"/>.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void FlushIfPending()
    {
        s_instance?.Flush();
        FerroChanges.TakeIfPending();
    }

    /// <summary>Records what a drawing draws. It has no other way to FerroUI: none is lost without a word.</summary>
    public void EnqueueDraw(ushort what, long drawing, ulong known, in FerroPaint fill, in FerroStroke stroke, ReadOnlySpan<double> numbers)
    {
        if (!FerroNative.IsUiThread) throw new InvalidOperationException("A drawing is recorded on the UI thread.");
        Add(_ring->Buffer, _ring->Capacity, _ring->WritePos, what, drawing, known, fill, stroke, numbers);
    }

    protected override void Draw()
    {
        if (*_ring->WritePos != 0) FerroNative.Api->RingFlush();
    }
}
