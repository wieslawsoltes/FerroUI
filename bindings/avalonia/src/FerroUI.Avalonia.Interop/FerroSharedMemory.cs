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
/// (~5-10 ns, zero P/Invoke, zero GC allocation).
/// </summary>
public sealed unsafe class FerroSharedSignals
{
    private static FerroSharedSignals? _instance;
    private readonly FerroSignalTableNative* _table;

    private FerroSharedSignals(FerroSignalTableNative* table)
    {
        _table = table;
    }

    public static FerroSharedSignals GetOrInit(long capacity = 4096)
    {
        if (_instance != null) return _instance;
        FerroNative.EnsureUiInitialized();
        var table = FerroNative.Api->SignalTable(capacity);
        if (table == null)
            FerroNative.Check(-1);
        _instance = new FerroSharedSignals(table);
        return _instance;
    }

    public uint Capacity => _table->Capacity;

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
    public long WatchProperty(ulong handle, long propertyId, int slot)
    {
        var id = FerroNative.Api->SignalWatch(slot, handle, propertyId);
        if (id < 0) FerroNative.Check((int)id);
        return id;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void Unbind(long bindingId) => FerroNative.Check(FerroNative.Api->SignalUnbind(bindingId));

    /// <summary>Direct shared-memory write of a double slot (zero P/Invoke, thread-safe).</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void WriteF64(int slot, double value)
    {
        Volatile.Write(ref _table->Values[slot], BitConverter.DoubleToUInt64Bits(value));
        Interlocked.Or(ref _table->Dirty[slot >> 6], 1UL << (slot & 63));
    }

    /// <summary>Direct shared-memory write of an i64/enum slot (zero P/Invoke, thread-safe).</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void WriteI64(int slot, long value)
    {
        Volatile.Write(ref _table->Values[slot], unchecked((ulong)value));
        Interlocked.Or(ref _table->Dirty[slot >> 6], 1UL << (slot & 63));
    }

    /// <summary>Direct shared-memory write of a bool slot (zero P/Invoke, thread-safe).</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void WriteBool(int slot, bool value)
    {
        Volatile.Write(ref _table->Values[slot], value ? 1UL : 0UL);
        Interlocked.Or(ref _table->Dirty[slot >> 6], 1UL << (slot & 63));
    }

    /// <summary>Direct shared-memory write of a handle slot (zero P/Invoke, thread-safe).</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void WriteHandle(int slot, ulong handle)
    {
        Volatile.Write(ref _table->Values[slot], handle);
        Interlocked.Or(ref _table->Dirty[slot >> 6], 1UL << (slot & 63));
    }

    /// <summary>Direct shared-memory load of a double slot (zero P/Invoke).</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public double ReadF64(int slot) => BitConverter.UInt64BitsToDouble(Volatile.Read(ref _table->Values[slot]));

    /// <summary>Direct shared-memory load of an i64/enum slot (zero P/Invoke).</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public long ReadI64(int slot) => unchecked((long)Volatile.Read(ref _table->Values[slot]));

    /// <summary>Direct shared-memory load of a bool slot (zero P/Invoke).</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public bool ReadBool(int slot) => Volatile.Read(ref _table->Values[slot]) != 0;

    /// <summary>Direct shared-memory load of a handle slot (zero P/Invoke).</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public ulong ReadHandle(int slot) => Volatile.Read(ref _table->Values[slot]);

    /// <summary>Direct shared-memory load of the monotonic slot version (zero P/Invoke).</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public ulong ReadVersion(int slot) => Volatile.Read(ref _table->Versions[slot]);

    /// <summary>Atomically tests and clears the UI->managed changed bit for a watched slot.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public bool TryConsumeChanged(int slot)
    {
        ulong mask = 1UL << (slot & 63);
        int word = slot >> 6;
        if ((Volatile.Read(ref _table->Changed[word]) & mask) == 0)
            return false;
        return (Interlocked.And(ref _table->Changed[word], ~mask) & mask) != 0;
    }

    /// <summary>Applies all dirty slots on the UI thread in one C ABI call.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public long Apply() => FerroNative.Api->SignalsApply();
}

/// <summary>
/// Shared-memory command ring writer (`FerroAvaloniaRing`) that encodes property writes,
/// tree mutations, style classes, pseudo classes, and custom drawing commands directly
/// into pinned shared memory with `Unsafe.WriteUnaligned` and commits in one C ABI flush.
/// </summary>
public sealed unsafe class FerroSharedRing
{
    public const ushort OpSetF64 = 1;
    public const ushort OpSetI64 = 2;
    public const ushort OpSetBool = 3;
    public const ushort OpSetHandle = 4;
    public const ushort OpSetStr16 = 5;
    public const ushort OpClear = 6;
    public const ushort OpAddChild = 7;
    public const ushort OpRemoveChild = 8;
    public const ushort OpStyleClassAdd = 9;
    public const ushort OpStyleClassRemove = 10;
    public const ushort OpPseudoClassSet = 11;
    public const ushort OpDrawRect = 20;
    public const ushort OpDrawRoundedRect = 21;
    public const ushort OpDrawEllipse = 22;
    public const ushort OpDrawLine = 23;
    public const ushort OpDrawText = 24;
    public const ushort OpDrawPushOpacity = 25;
    public const ushort OpDrawPushClip = 26;
    public const ushort OpDrawPop = 27;
    public const ushort OpDrawPath = 28;
    public const ushort OpDrawPushTransform = 29;
    public const ushort OpInvalidateVisual = 30;
    public const ushort OpInvalidateMeasure = 31;
    public const ushort OpInvalidateArrange = 32;

    private static FerroSharedRing? _instance;
    private readonly FerroAvaloniaRingNative* _ring;
    private uint _pos;
    private int _batchDepth;

    private FerroSharedRing(FerroAvaloniaRingNative* ring) => _ring = ring;

    public static FerroSharedRing GetOrInit(uint capacityBytes = 256 * 1024)
    {
        if (_instance != null) return _instance;
        var ring = FerroNative.Api->RingInit(capacityBytes);
        if (ring == null) FerroNative.Check(-1);
        _instance = new FerroSharedRing(ring);
        return _instance;
    }

    public bool IsBatching => _batchDepth > 0;
    public uint Capacity => _ring->Capacity;
    public ulong AppliedCount => Volatile.Read(ref *_ring->AppliedCount);
    public ulong ErrorCount => Volatile.Read(ref *_ring->ErrorCount);

    public BatchScope BeginBatch()
    {
        _batchDepth++;
        return new BatchScope(this);
    }

    public readonly struct BatchScope : IDisposable
    {
        private readonly FerroSharedRing _owner;
        internal BatchScope(FerroSharedRing owner) => _owner = owner;
        public void Dispose()
        {
            if (--_owner._batchDepth <= 0)
            {
                _owner._batchDepth = 0;
                _owner.Flush();
            }
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private byte* Reserve(uint size)
    {
        if (_pos + size > _ring->Capacity)
        {
            Flush();
            if (size > _ring->Capacity)
                throw new InvalidOperationException($"Command size {size} exceeds ring capacity {_ring->Capacity}.");
        }
        var p = _ring->Buffer + _pos;
        _pos += size;
        return p;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueSetF64(ulong handle, long propertyId, double value)
    {
        var p = Reserve(32);
        Unsafe.WriteUnaligned(p, OpSetF64);
        Unsafe.WriteUnaligned(p + 2, (ushort)0);
        Unsafe.WriteUnaligned(p + 4, 32u);
        Unsafe.WriteUnaligned(p + 8, handle);
        Unsafe.WriteUnaligned(p + 16, propertyId);
        Unsafe.WriteUnaligned(p + 24, value);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueSetI64(ulong handle, long propertyId, long value)
    {
        var p = Reserve(32);
        Unsafe.WriteUnaligned(p, OpSetI64);
        Unsafe.WriteUnaligned(p + 2, (ushort)0);
        Unsafe.WriteUnaligned(p + 4, 32u);
        Unsafe.WriteUnaligned(p + 8, handle);
        Unsafe.WriteUnaligned(p + 16, propertyId);
        Unsafe.WriteUnaligned(p + 24, value);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueSetBool(ulong handle, long propertyId, bool value)
    {
        var p = Reserve(32);
        Unsafe.WriteUnaligned(p, OpSetBool);
        Unsafe.WriteUnaligned(p + 2, (ushort)0);
        Unsafe.WriteUnaligned(p + 4, 32u);
        Unsafe.WriteUnaligned(p + 8, handle);
        Unsafe.WriteUnaligned(p + 16, propertyId);
        Unsafe.WriteUnaligned(p + 24, value ? 1UL : 0UL);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueSetHandle(ulong handle, long propertyId, ulong valueHandle)
    {
        var p = Reserve(32);
        Unsafe.WriteUnaligned(p, OpSetHandle);
        Unsafe.WriteUnaligned(p + 2, (ushort)0);
        Unsafe.WriteUnaligned(p + 4, 32u);
        Unsafe.WriteUnaligned(p + 8, handle);
        Unsafe.WriteUnaligned(p + 16, propertyId);
        Unsafe.WriteUnaligned(p + 24, valueHandle);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueSetStr16(ulong handle, long propertyId, string? text)
    {
        var s = text ?? string.Empty;
        uint units = (uint)s.Length;
        uint byteLen = units * 2;
        uint size = (32u + byteLen + 7u) & ~7u;
        var p = Reserve(size);
        Unsafe.WriteUnaligned(p, OpSetStr16);
        Unsafe.WriteUnaligned(p + 2, (ushort)0);
        Unsafe.WriteUnaligned(p + 4, size);
        Unsafe.WriteUnaligned(p + 8, handle);
        Unsafe.WriteUnaligned(p + 16, propertyId);
        Unsafe.WriteUnaligned(p + 24, units);
        Unsafe.WriteUnaligned(p + 28, 0u);
        if (units > 0)
        {
            fixed (char* src = s)
            {
                Buffer.MemoryCopy(src, p + 32, byteLen, byteLen);
            }
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueAddChild(ulong parent, ulong child)
    {
        var p = Reserve(24);
        Unsafe.WriteUnaligned(p, OpAddChild);
        Unsafe.WriteUnaligned(p + 2, (ushort)0);
        Unsafe.WriteUnaligned(p + 4, 24u);
        Unsafe.WriteUnaligned(p + 8, parent);
        Unsafe.WriteUnaligned(p + 16, child);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueRemoveChild(ulong parent, ulong child)
    {
        var p = Reserve(24);
        Unsafe.WriteUnaligned(p, OpRemoveChild);
        Unsafe.WriteUnaligned(p + 2, (ushort)0);
        Unsafe.WriteUnaligned(p + 4, 24u);
        Unsafe.WriteUnaligned(p + 8, parent);
        Unsafe.WriteUnaligned(p + 16, child);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueStyleClass(ulong handle, string className, bool add)
    {
        var maxBytes = System.Text.Encoding.UTF8.GetByteCount(className);
        uint size = (uint)((24 + maxBytes + 7) & ~7);
        var p = Reserve(size);
        Unsafe.WriteUnaligned(p, add ? OpStyleClassAdd : OpStyleClassRemove);
        Unsafe.WriteUnaligned(p + 2, (ushort)0);
        Unsafe.WriteUnaligned(p + 4, size);
        Unsafe.WriteUnaligned(p + 8, handle);
        int written = System.Text.Encoding.UTF8.GetBytes(className, new Span<byte>(p + 24, maxBytes));
        Unsafe.WriteUnaligned(p + 16, (uint)written);
        Unsafe.WriteUnaligned(p + 20, 0u);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueuePseudoClass(ulong handle, string pseudoClass, bool active)
    {
        var maxBytes = System.Text.Encoding.UTF8.GetByteCount(pseudoClass);
        uint size = (uint)((24 + maxBytes + 7) & ~7);
        var p = Reserve(size);
        Unsafe.WriteUnaligned(p, OpPseudoClassSet);
        Unsafe.WriteUnaligned(p + 2, active ? (ushort)1 : (ushort)0);
        Unsafe.WriteUnaligned(p + 4, size);
        Unsafe.WriteUnaligned(p + 8, handle);
        int written = System.Text.Encoding.UTF8.GetBytes(pseudoClass, new Span<byte>(p + 24, maxBytes));
        Unsafe.WriteUnaligned(p + 16, (uint)written);
        Unsafe.WriteUnaligned(p + 20, 0u);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawRect(long ctx, double x, double y, double w, double h, uint fillArgb, uint strokeArgb, double thickness)
    {
        var p = Reserve(64);
        Unsafe.WriteUnaligned(p, OpDrawRect);
        Unsafe.WriteUnaligned(p + 2, (ushort)0);
        Unsafe.WriteUnaligned(p + 4, 64u);
        Unsafe.WriteUnaligned(p + 8, ctx);
        Unsafe.WriteUnaligned(p + 16, x);
        Unsafe.WriteUnaligned(p + 24, y);
        Unsafe.WriteUnaligned(p + 32, w);
        Unsafe.WriteUnaligned(p + 40, h);
        Unsafe.WriteUnaligned(p + 48, fillArgb);
        Unsafe.WriteUnaligned(p + 52, strokeArgb);
        Unsafe.WriteUnaligned(p + 56, thickness);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueInvalidate(ulong handle, ushort op)
    {
        var p = Reserve(16);
        Unsafe.WriteUnaligned(p, op);
        Unsafe.WriteUnaligned(p + 2, (ushort)0);
        Unsafe.WriteUnaligned(p + 4, 16u);
        Unsafe.WriteUnaligned(p + 8, handle);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public long Flush()
    {
        if (_pos == 0) return 0;
        uint bytes = _pos;
        _pos = 0;
        Volatile.Write(ref *_ring->WritePos, bytes);
        return FerroNative.Api->RingFlush();
    }
}
