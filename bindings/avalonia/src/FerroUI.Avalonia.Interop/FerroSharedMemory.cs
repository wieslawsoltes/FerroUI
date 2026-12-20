using System;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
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
    public long WatchProperty(ulong handle, long propertyId, int slot)
    {
        var id = FerroNative.Api->SignalWatch(slot, handle, propertyId);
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
    public void WriteHandle(int slot, ulong handle)
    {
        CheckSlot(slot);
        Volatile.Write(ref _table->Values[slot], handle);
        Interlocked.Or(ref _table->Dirty[slot >> 6], 1UL << (slot & 63));
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public double ReadF64(int slot)
    {
        CheckSlot(slot);
        return BitConverter.UInt64BitsToDouble(Volatile.Read(ref _table->Values[slot]));
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public long ReadI64(int slot)
    {
        CheckSlot(slot);
        return unchecked((long)Volatile.Read(ref _table->Values[slot]));
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public bool ReadBool(int slot)
    {
        CheckSlot(slot);
        return Volatile.Read(ref _table->Values[slot]) != 0;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public ulong ReadHandle(int slot)
    {
        CheckSlot(slot);
        return Volatile.Read(ref _table->Values[slot]);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public ulong ReadVersion(int slot)
    {
        CheckSlot(slot);
        return Volatile.Read(ref _table->Versions[slot]);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public bool TryConsumeChanged(int slot)
    {
        CheckSlot(slot);
        ulong mask = 1UL << (slot & 63);
        int word = slot >> 6;
        if ((Volatile.Read(ref _table->Changed[word]) & mask) == 0)
            return false;
        return (Interlocked.And(ref _table->Changed[word], ~mask) & mask) != 0;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public long Apply() => FerroNative.Api->SignalsApply();
}

/// <summary>
/// Shared-memory command ring writer (`FerroAvaloniaRing` v2) that encodes property writes,
/// tree mutations, brushes, transforms, layout/grid/canvas ops, style/pseudo classes, and
/// drawing commands directly into pinned shared memory with `Unsafe.WriteUnaligned` and
/// commits in one C ABI flush.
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
    public const ushort OpSetSolidBrush = 12;
    public const ushort OpSetTransform = 13;
    public const ushort OpPanelInsertChild = 14;
    public const ushort OpPanelMoveChild = 15;
    public const ushort OpPanelClear = 16;
    public const ushort OpCanvasSetPos = 17;
    public const ushort OpGridSetCell = 18;
    public const ushort OpSetScrollOffset = 19;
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
    public const ushort OpSetThickness = 33;
    public const ushort OpSetCornerRadius = 34;

    private static readonly Lock s_initLock = new();
    private static FerroSharedRing? _instance;
    private static FerroSharedRing? s_activeBatchRing;
    private readonly FerroAvaloniaRingNative* _ring;
    private byte* _buf;
    private uint _cap;
    private uint _pos;
    private int _batchDepth;

    private FerroSharedRing(FerroAvaloniaRingNative* ring)
    {
        _ring = ring;
        _buf = ring->Buffer;
        _cap = ring->Capacity;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static FerroSharedRing? TryGetExisting() => Volatile.Read(ref _instance);

    /// <summary>Fast-path accessor returning the ring ONLY when an active batch is open (single field read).</summary>
    public static FerroSharedRing? ActiveBatchRing
    {
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        get => s_activeBatchRing;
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

    public bool IsBatching => _batchDepth > 0;
    public bool HasPending => _pos > 0;
    public uint Capacity => _cap;
    public ulong AppliedCount => Volatile.Read(ref *_ring->AppliedCount);
    public ulong ErrorCount => Volatile.Read(ref *_ring->ErrorCount);

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public BatchScope BeginBatch()
    {
        if (++_batchDepth == 1)
            s_activeBatchRing = this;
        return new BatchScope(this, _batchDepth);
    }

    public struct BatchScope : IDisposable
    {
        private FerroSharedRing? _owner;
        internal BatchScope(FerroSharedRing owner, int _) => _owner = owner;
        public void Dispose()
        {
            var owner = _owner;
            if (owner == null) return;
            _owner = null;
            if (--owner._batchDepth <= 0)
            {
                owner._batchDepth = 0;
                s_activeBatchRing = null;
                if (owner._pos != 0)
                    owner.Flush();
            }
        }
    }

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

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static void WriteHeader(byte* p, ushort op, ushort flags, uint size)
    {
        Unsafe.WriteUnaligned(p, (ulong)op | ((ulong)flags << 16) | ((ulong)size << 32));
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private byte* Reserve(uint size)
    {
        if (FerroNative.IsUiThread && size <= _cap - _pos)
        {
            var p = _buf + _pos;
            _pos += size;
            return p;
        }
        return ReserveSlow(size);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private byte* ReserveSlow(uint size)
    {
        if (!FerroNative.IsUiThread)
            return null;
        _buf = _ring->Buffer;
        _cap = _ring->Capacity;
        if (size > _cap)
            return null;
        int retries = 0;
        while (size > _cap - _pos)
        {
            if (retries++ >= 4)
                return null;
            Flush();
            _buf = _ring->Buffer;
            _cap = _ring->Capacity;
            if (size > _cap)
                return null;
        }
        var p = _buf + _pos;
        _pos += size;
        return p;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueSetF64(ulong handle, long propertyId, double value)
    {
        var p = Reserve(32);
        if (p == null) { FerroNative.SetF64(handle, propertyId, value); return; }
        WriteHeader(p, OpSetF64, 0, 32u);
        Unsafe.WriteUnaligned(p + 8, handle);
        Unsafe.WriteUnaligned(p + 16, propertyId);
        Unsafe.WriteUnaligned(p + 24, value);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueSetI64(ulong handle, long propertyId, long value)
    {
        var p = Reserve(32);
        if (p == null) { FerroNative.SetI64(handle, propertyId, value); return; }
        WriteHeader(p, OpSetI64, 0, 32u);
        Unsafe.WriteUnaligned(p + 8, handle);
        Unsafe.WriteUnaligned(p + 16, propertyId);
        Unsafe.WriteUnaligned(p + 24, value);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueSetBool(ulong handle, long propertyId, bool value)
    {
        var p = Reserve(32);
        if (p == null) { FerroNative.SetBool(handle, propertyId, value); return; }
        WriteHeader(p, OpSetBool, 0, 32u);
        Unsafe.WriteUnaligned(p + 8, handle);
        Unsafe.WriteUnaligned(p + 16, propertyId);
        Unsafe.WriteUnaligned(p + 24, value ? 1UL : 0UL);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueSetHandle(ulong handle, long propertyId, ulong valueHandle)
    {
        var p = Reserve(32);
        if (p == null) { FerroNative.SetHandle(handle, propertyId, valueHandle); return; }
        WriteHeader(p, OpSetHandle, 0, 32u);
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
        if (p == null)
        {
            FerroNative.SetStr16(handle, propertyId, s);
            return;
        }
        WriteHeader(p, OpSetStr16, 0, size);
        Unsafe.WriteUnaligned(p + 8, handle);
        Unsafe.WriteUnaligned(p + 16, propertyId);
        Unsafe.WriteUnaligned(p + 24, (ulong)units);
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
        if (p == null) { FerroNative.AddChild(parent, child); return; }
        WriteHeader(p, OpAddChild, 0, 24u);
        Unsafe.WriteUnaligned(p + 8, parent);
        Unsafe.WriteUnaligned(p + 16, child);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueRemoveChild(ulong parent, ulong child)
    {
        var p = Reserve(24);
        if (p == null) { FerroNative.RemoveChild(parent, child); return; }
        WriteHeader(p, OpRemoveChild, 0, 24u);
        Unsafe.WriteUnaligned(p + 8, parent);
        Unsafe.WriteUnaligned(p + 16, child);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueSetSolidBrush(ulong handle, int propSlot, uint argb, bool isNull = false)
    {
        var p = Reserve(24);
        if (p == null) { FerroNative.Api->SetSolidBrush(handle, propSlot, argb, isNull ? (byte)1 : (byte)0); return; }
        WriteHeader(p, OpSetSolidBrush, isNull ? (ushort)1 : (ushort)0, 24u);
        Unsafe.WriteUnaligned(p + 8, handle);
        Unsafe.WriteUnaligned(p + 16, propSlot);
        Unsafe.WriteUnaligned(p + 20, argb);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueClear(ulong handle, long propertyId)
    {
        var p = Reserve(24);
        if (p == null) { FerroNative.Clear(handle, propertyId); return; }
        WriteHeader(p, OpClear, 0, 24u);
        Unsafe.WriteUnaligned(p + 8, handle);
        Unsafe.WriteUnaligned(p + 16, propertyId);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueSetThickness(ulong handle, int propSlot, double l, double t, double r, double b)
    {
        var p = Reserve(48);
        if (p == null) { FerroNative.Api->SetThickness(handle, propSlot, l, t, r, b); return; }
        WriteHeader(p, OpSetThickness, (ushort)propSlot, 48u);
        Unsafe.WriteUnaligned(p + 8, handle);
        Unsafe.WriteUnaligned(p + 16, l);
        Unsafe.WriteUnaligned(p + 24, t);
        Unsafe.WriteUnaligned(p + 32, r);
        Unsafe.WriteUnaligned(p + 40, b);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueSetCornerRadius(ulong handle, double tl, double tr, double br, double bl)
    {
        var p = Reserve(48);
        if (p == null) { FerroNative.Api->SetCornerRadius(handle, tl, tr, br, bl); return; }
        WriteHeader(p, OpSetCornerRadius, 0, 48u);
        Unsafe.WriteUnaligned(p + 8, handle);
        Unsafe.WriteUnaligned(p + 16, tl);
        Unsafe.WriteUnaligned(p + 24, tr);
        Unsafe.WriteUnaligned(p + 32, br);
        Unsafe.WriteUnaligned(p + 40, bl);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueSetTransform(ulong handle, double tx, double ty, double angleDeg, double sx, double sy)
    {
        var p = Reserve(56);
        if (p == null) { FerroNative.Api->SetTransform(handle, tx, ty, angleDeg, sx, sy); return; }
        WriteHeader(p, OpSetTransform, 0, 56u);
        Unsafe.WriteUnaligned(p + 8, handle);
        Unsafe.WriteUnaligned(p + 16, tx);
        Unsafe.WriteUnaligned(p + 24, ty);
        Unsafe.WriteUnaligned(p + 32, angleDeg);
        Unsafe.WriteUnaligned(p + 40, sx);
        Unsafe.WriteUnaligned(p + 48, sy);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueuePanelInsertChild(ulong parent, int index, ulong child)
    {
        var p = Reserve(32);
        if (p == null) { FerroNative.Api->PanelInsertChild(parent, index, child); return; }
        WriteHeader(p, OpPanelInsertChild, 0, 32u);
        Unsafe.WriteUnaligned(p + 8, parent);
        Unsafe.WriteUnaligned(p + 16, child);
        Unsafe.WriteUnaligned(p + 24, (ulong)(uint)index);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueuePanelMoveChild(ulong parent, int oldIndex, int newIndex)
    {
        var p = Reserve(24);
        if (p == null) { FerroNative.Api->PanelMoveChild(parent, oldIndex, newIndex); return; }
        WriteHeader(p, OpPanelMoveChild, 0, 24u);
        Unsafe.WriteUnaligned(p + 8, parent);
        Unsafe.WriteUnaligned(p + 16, oldIndex);
        Unsafe.WriteUnaligned(p + 20, newIndex);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueuePanelClear(ulong parent)
    {
        var p = Reserve(16);
        if (p == null) { FerroNative.Api->PanelClear(parent); return; }
        WriteHeader(p, OpPanelClear, 0, 16u);
        Unsafe.WriteUnaligned(p + 8, parent);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueCanvasSetPos(ulong child, double left, double top)
    {
        var p = Reserve(32);
        if (p == null) { FerroNative.Api->CanvasSetPos(child, left, top); return; }
        WriteHeader(p, OpCanvasSetPos, 0, 32u);
        Unsafe.WriteUnaligned(p + 8, child);
        Unsafe.WriteUnaligned(p + 16, left);
        Unsafe.WriteUnaligned(p + 24, top);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueGridSetCell(ulong child, int row, int col, int rowSpan, int colSpan)
    {
        var p = Reserve(32);
        if (p == null) { FerroNative.Api->GridSetCell(child, row, col, rowSpan, colSpan); return; }
        WriteHeader(p, OpGridSetCell, 0, 32u);
        Unsafe.WriteUnaligned(p + 8, child);
        Unsafe.WriteUnaligned(p + 16, row);
        Unsafe.WriteUnaligned(p + 20, col);
        Unsafe.WriteUnaligned(p + 24, rowSpan);
        Unsafe.WriteUnaligned(p + 28, colSpan);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueSetScrollOffset(ulong scroller, double x, double y)
    {
        var p = Reserve(32);
        if (p == null) { FerroNative.Api->ScrollSetOffset(scroller, x, y); return; }
        WriteHeader(p, OpSetScrollOffset, 0, 32u);
        Unsafe.WriteUnaligned(p + 8, scroller);
        Unsafe.WriteUnaligned(p + 16, x);
        Unsafe.WriteUnaligned(p + 24, y);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueStyleClass(ulong handle, string className, bool add)
    {
        var maxBytes = Encoding.UTF8.GetByteCount(className);
        uint size = (uint)((24 + maxBytes + 7) & ~7);
        var p = Reserve(size);
        if (p == null)
        {
            if (add) FerroNative.StyleClassAdd(handle, className);
            else FerroNative.StyleClassRemove(handle, className);
            return;
        }
        WriteHeader(p, add ? OpStyleClassAdd : OpStyleClassRemove, 0, size);
        Unsafe.WriteUnaligned(p + 8, handle);
        int written = Encoding.UTF8.GetBytes(className, new Span<byte>(p + 24, maxBytes));
        Unsafe.WriteUnaligned(p + 16, (ulong)(uint)written);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueuePseudoClass(ulong handle, string pseudoClass, bool active)
    {
        var maxBytes = Encoding.UTF8.GetByteCount(pseudoClass);
        uint size = (uint)((24 + maxBytes + 7) & ~7);
        var p = Reserve(size);
        if (p == null)
        {
            FerroNative.SetPseudoClass(handle, pseudoClass, active);
            return;
        }
        WriteHeader(p, OpPseudoClassSet, active ? (ushort)1 : (ushort)0, size);
        Unsafe.WriteUnaligned(p + 8, handle);
        int written = Encoding.UTF8.GetBytes(pseudoClass, new Span<byte>(p + 24, maxBytes));
        Unsafe.WriteUnaligned(p + 16, (ulong)(uint)written);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawRect(long ctx, double x, double y, double w, double h, uint fillArgb, uint strokeArgb, double thickness)
    {
        var p = Reserve(64);
        if (p == null) { FerroNative.DrawRect(ctx, x, y, w, h, 0, 0, fillArgb, strokeArgb, thickness); return; }
        WriteHeader(p, OpDrawRect, 0, 64u);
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
    public void EnqueueDrawRoundedRect(long ctx, double x, double y, double w, double h, double rx, double ry, uint fillArgb, uint strokeArgb, double thickness)
    {
        var p = Reserve(80);
        if (p == null) { FerroNative.DrawRect(ctx, x, y, w, h, rx, ry, fillArgb, strokeArgb, thickness); return; }
        WriteHeader(p, OpDrawRoundedRect, 0, 80u);
        Unsafe.WriteUnaligned(p + 8, ctx);
        Unsafe.WriteUnaligned(p + 16, x);
        Unsafe.WriteUnaligned(p + 24, y);
        Unsafe.WriteUnaligned(p + 32, w);
        Unsafe.WriteUnaligned(p + 40, h);
        Unsafe.WriteUnaligned(p + 48, rx);
        Unsafe.WriteUnaligned(p + 56, ry);
        Unsafe.WriteUnaligned(p + 64, fillArgb);
        Unsafe.WriteUnaligned(p + 68, strokeArgb);
        Unsafe.WriteUnaligned(p + 72, thickness);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueInvalidate(ulong handle, ushort op)
    {
        var p = Reserve(16);
        if (p == null) { FerroNative.Api->Invalidate(handle, op - OpInvalidateVisual); return; }
        WriteHeader(p, op, 0, 16u);
        Unsafe.WriteUnaligned(p + 8, handle);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public long Flush()
    {
        if (_pos == 0 || !FerroNative.IsUiThread) return 0;
        uint bytes = _pos;
        _pos = 0;
        Volatile.Write(ref *_ring->WritePos, bytes);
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
