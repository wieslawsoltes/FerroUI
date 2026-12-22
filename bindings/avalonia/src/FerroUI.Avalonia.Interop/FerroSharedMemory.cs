using System;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Threading;

namespace FerroUI.Avalonia.Interop;

public enum FerroSignalKind : int
{
    Free = 0,
    I64 = 1,
    F64 = 2,
    Bool = 3,
    Handle = 4,
    Text = 5,
}

/// <summary>
/// Lock-free direct shared-memory view over FerroUI's pinned `FerroSignalTable`.
/// Property reads and writes execute as raw `Volatile`/`Interlocked` memory operations
/// (~15 ns, zero P/Invoke, zero GC allocation).
/// </summary>
public sealed unsafe class FerroSharedSignals
{
    private static readonly Lock s_initLock = new();
    private static FerroSharedSignals? _instance;
    private readonly FerroSignalTableNative* _table;
    private readonly uint _capacity;

    private FerroSharedSignals(FerroSignalTableNative* table)
    {
        _table = table;
        _capacity = table->Capacity;
    }

    public static FerroSharedSignals GetOrInit(long capacity = 4096)
    {
        var inst = Volatile.Read(ref _instance);
        if (inst != null) return inst;
        lock (s_initLock)
        {
            if (_instance != null) return _instance;
            FerroNative.EnsureUiInitialized();
            var table = FerroNative.Api->SignalTable(capacity);
            if (table == null)
                FerroNative.Check(-1);
            inst = new FerroSharedSignals(table);
            Volatile.Write(ref _instance, inst);
            return inst;
        }
    }

    public uint Capacity => _capacity;

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private void CheckSlot(int slot)
    {
        if ((uint)slot >= _capacity)
            ThrowOutOfRange(slot);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private void ThrowOutOfRange(int slot)
        => throw new ArgumentOutOfRangeException(nameof(slot), $"Signal slot {slot} is outside capacity {_capacity}.");

    /// <summary>A slot whose value goes to a property of an element with <see cref="Apply"/>.</summary>
    public static FerroSignal<T> Bind<T>(ulong handle, long propertyId) where T : unmanaged
    {
        var signals = GetOrInit();
        int slot = signals.AllocSlot(typeof(T) == typeof(double) ? FerroSignalKind.F64 : typeof(T) == typeof(bool) ? FerroSignalKind.Bool : FerroSignalKind.I64);
        return new FerroSignal<T>(signals, slot, signals.BindProperty(slot, handle, propertyId));
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public int AllocSlot(FerroSignalKind kind)
    {
        var slot = FerroNative.Api->SignalNew((int)kind);
        if (slot < 0) FerroNative.Check((int)slot);
        return (int)slot;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void FreeSlot(int slot) => FerroNative.Check(FerroNative.Api->SignalFree(slot));

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public long BindProperty(int slot, ulong handle, long propertyId)
    {
        var id = FerroNative.Api->SignalBind(slot, handle, propertyId);
        if (id < 0) FerroNative.Check((int)id);
        return id;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void Unbind(long bindingId) => FerroNative.Check(FerroNative.Api->SignalUnbind(bindingId));

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void WriteF64(int slot, double value)
    {
        CheckSlot(slot);
        Volatile.Write(ref _table->Values[slot], BitConverter.DoubleToUInt64Bits(value));
        Interlocked.Or(ref _table->Dirty[slot >> 6], 1UL << (slot & 63));
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void WriteI64(int slot, long value)
    {
        CheckSlot(slot);
        Volatile.Write(ref _table->Values[slot], unchecked((ulong)value));
        Interlocked.Or(ref _table->Dirty[slot >> 6], 1UL << (slot & 63));
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void WriteBool(int slot, bool value)
    {
        CheckSlot(slot);
        Volatile.Write(ref _table->Values[slot], value ? 1UL : 0UL);
        Interlocked.Or(ref _table->Dirty[slot >> 6], 1UL << (slot & 63));
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public long Apply() => FerroNative.Api->SignalsApply();
}

/// <summary>The ring in shared memory for what a drawing draws: records are written there one after the other, and FerroUI draws them with one
/// call. Everything else goes to FerroUI at once: a value is a store in the object itself (<see cref="FerroSlots"/>).</summary>
public sealed unsafe class FerroSharedRing
{
    public const ushort OpDraw = 20;

    private static readonly Lock s_initLock = new();
    private static FerroSharedRing? _instance;
    private readonly FerroAvaloniaRingNative* _ring;
    private readonly byte* _buf;
    private readonly uint _cap;
    private uint _pos;

    private FerroSharedRing(FerroAvaloniaRingNative* ring)
    {
        _ring = ring;
        _buf = ring->Buffer;
        _cap = ring->Capacity;
    }

    public static FerroSharedRing GetOrInit(uint capacityBytes = 512 * 1024)
    {
        var inst = Volatile.Read(ref _instance);
        if (inst != null) return inst;
        lock (s_initLock)
        {
            if (_instance != null) return _instance;
            var ring = FerroNative.Api->RingInit(capacityBytes);
            if (ring == null) FerroNative.Check(-1);
            inst = new FerroSharedRing(ring);
            Volatile.Write(ref _instance, inst);
            return inst;
        }
    }

    public ulong AppliedCount => Volatile.Read(ref *_ring->AppliedCount);
    public ulong ErrorCount => Volatile.Read(ref *_ring->ErrorCount);

    /// <summary>Whether records wait for FerroUI.</summary>
    public static bool IsPending => Volatile.Read(ref _instance) is { _pos: not 0 };

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void FlushIfPending()
    {
        var inst = Volatile.Read(ref _instance);
        if (inst != null && inst._pos != 0)
        {
            inst.Flush();
        }
        FerroChanges.TakeIfPending();
    }

    /// <summary>Records what a drawing draws (`FerroDrawRecord`).</summary>
    public void EnqueueDraw(ushort what, long drawing, ulong known, in FerroPaint fill, in FerroStroke stroke, ReadOnlySpan<double> numbers)
    {
        uint size = 72 + (uint)numbers.Length * 8;
        // A drawing has no other way to FerroUI: none is lost without a word.
        if (!FerroNative.IsUiThread) throw new InvalidOperationException("A drawing is recorded on the UI thread.");
        if (size > _cap) throw new InvalidOperationException($"A record of a drawing of {size} bytes does not fit into the ring.");
        while (size > _cap - _pos) Flush();
        byte* p = _buf + _pos;
        _pos += size;
        *(ulong*)p = OpDraw | (ulong)what << 16 | (ulong)size << 32;
        *(long*)(p + 8) = drawing;
        *(ulong*)(p + 16) = known;
        *(FerroPaint*)(p + 24) = fill;
        *(FerroStroke*)(p + 40) = stroke;
        numbers.CopyTo(new Span<double>(p + 72, numbers.Length));
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public long Flush()
    {
        if (_pos == 0 || !FerroNative.IsUiThread) return 0;
        uint bytes = _pos;
        _pos = 0;
        Volatile.Write(ref *_ring->WritePos, bytes);
        // What .NET writes while FerroUI reads is of the next batch.
        return FerroNative.Api->RingFlush();
    }
}

/// <summary>A slot of the shared signals that is bound to a property: a write is a store in shared memory.</summary>
public readonly struct FerroSignal<T>(FerroSharedSignals signals, int slot, long binding) : IDisposable where T : unmanaged
{
    public void Write(T value)
    {
        if (typeof(T) == typeof(double)) signals.WriteF64(slot, Unsafe.As<T, double>(ref value));
        else if (typeof(T) == typeof(bool)) signals.WriteBool(slot, Unsafe.As<T, bool>(ref value));
        else signals.WriteI64(slot, Unsafe.SizeOf<T>() == 4 ? Unsafe.As<T, int>(ref value) : Unsafe.As<T, long>(ref value));
    }

    public long Apply() => signals.Apply();

    public void Dispose()
    {
        signals.Unbind(binding);
        signals.FreeSlot(slot);
    }
}
