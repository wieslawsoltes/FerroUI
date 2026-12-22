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

    public uint Capacity => _table->Capacity;

    /// <summary>A slot whose value goes to a property of an element with <see cref="Apply"/>.</summary>
    public static FerroSignal<T> Bind<T>(ulong handle, long propertyId) where T : unmanaged
    {
        var signals = GetOrInit();
        int slot = signals.AllocSlot(typeof(T) == typeof(double) ? FerroSignalKind.F64 : typeof(T) == typeof(bool) ? FerroSignalKind.Bool : FerroSignalKind.I64);
        return new FerroSignal<T>(signals, slot, signals.BindProperty(slot, handle, propertyId));
    }

    public int AllocSlot(FerroSignalKind kind)
    {
        long slot = FerroNative.Api->SignalNew((int)kind);
        if (slot < 0) FerroNative.Check((int)slot);
        return (int)slot;
    }

    public void WriteF64(int slot, double value) => Write(slot, BitConverter.DoubleToUInt64Bits(value));
    public void WriteI64(int slot, long value) => Write(slot, (ulong)value);
    public void WriteBool(int slot, bool value) => Write(slot, value ? 1UL : 0);

    /// <summary>The value, and then the mark that it is another one. Any thread.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private void Write(int slot, ulong bits)
    {
        ArgumentOutOfRangeException.ThrowIfGreaterThanOrEqual((uint)slot, _table->Capacity, nameof(slot));
        Volatile.Write(ref _table->Values[slot], bits);
        Interlocked.Or(ref _table->Dirty[slot >> 6], 1UL << slot);
    }
}

/// <summary>A slot of the shared signals that is bound to a property.</summary>
public readonly struct FerroSignal<T>(FerroSharedSignals signals, int slot, long binding) : IDisposable where T : unmanaged
{
    public void Write(T value)
    {
        if (typeof(T) == typeof(double)) signals.WriteF64(slot, Unsafe.BitCast<T, double>(value));
        else if (typeof(T) == typeof(bool)) signals.WriteBool(slot, Unsafe.BitCast<T, bool>(value));
        else signals.WriteI64(slot, Unsafe.SizeOf<T>() == 4 ? Unsafe.BitCast<T, int>(value) : Unsafe.BitCast<T, long>(value));
    }

    public long Apply() => signals.Apply();

    public void Dispose()
    {
        signals.Unbind(binding);
        signals.FreeSlot(slot);
    }
}

/// <summary>The ring in shared memory for what a drawing draws (`ring.rs`): records are written there one after the other, and FerroUI draws them
/// with one call. Everything else goes to FerroUI at once: a value is a store in the object itself (<see cref="FerroSlots"/>).</summary>
public sealed unsafe class FerroSharedRing
{
    private static FerroSharedRing? s_instance;
    /// <summary>Where the next record goes: 0 when none waits. UI thread only.</summary>
    private static uint s_position;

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
        if (s_position != 0) s_instance!.Flush();
        FerroChanges.TakeIfPending();
    }

    /// <summary>Records what a drawing draws (`FerroDrawRecord`).</summary>
    public void EnqueueDraw(ushort what, long drawing, ulong known, in FerroPaint fill, in FerroStroke stroke, ReadOnlySpan<double> numbers)
    {
        uint size = (uint)(sizeof(FerroDrawRecord) + numbers.Length * sizeof(double));
        // A drawing has no other way to FerroUI: none is lost without a word.
        if (!FerroNative.IsUiThread) throw new InvalidOperationException("A drawing is recorded on the UI thread.");
        if (size > _ring->Capacity) throw new InvalidOperationException($"A record of a drawing of {size} bytes does not fit into the ring.");
        while (size > _ring->Capacity - s_position) Flush();
        var record = (FerroDrawRecord*)(_ring->Buffer + s_position);
        s_position += size;
        *record = new() { Header = (ulong)FerroRingOp.Draw | (ulong)what << 16 | (ulong)size << 32, Token = drawing, Object = known, Fill = fill, Stroke = stroke };
        numbers.CopyTo(new Span<double>(record + 1, numbers.Length));
    }

    public void Flush()
    {
        if (s_position == 0 || !FerroNative.IsUiThread) return;
        Volatile.Write(ref *_ring->WritePos, s_position);
        // What .NET writes while FerroUI reads is of the next batch.
        s_position = 0;
        FerroNative.Api->RingFlush();
    }
}
