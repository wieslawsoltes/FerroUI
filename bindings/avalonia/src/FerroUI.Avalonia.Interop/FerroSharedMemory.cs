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

    private static readonly Lock s_initLock = new();
    private static FerroSharedRing? _instance;
    private readonly FerroAvaloniaRingNative* _ring;
    private uint _pos;
    private int _batchDepth;

    private FerroSharedRing(FerroAvaloniaRingNative* ring) => _ring = ring;

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    internal static FerroSharedRing? TryGetExisting() => Volatile.Read(ref _instance);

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
    public uint Capacity => _ring->Capacity;
    public ulong AppliedCount => Volatile.Read(ref *_ring->AppliedCount);
    public ulong ErrorCount => Volatile.Read(ref *_ring->ErrorCount);

    public BatchScope BeginBatch()
    {
        _batchDepth++;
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
                owner.Flush();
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
                return null;
        }
        var p = _ring->Buffer + _pos;
        _pos += size;
        return p;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueSetF64(ulong handle, long propertyId, double value)
    {
        var p = Reserve(32);
        if (p == null) { FerroNative.SetF64(handle, propertyId, value); return; }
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
        if (p == null) { FerroNative.SetI64(handle, propertyId, value); return; }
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
        if (p == null) { FerroNative.SetBool(handle, propertyId, value); return; }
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
        if (p == null) { FerroNative.SetHandle(handle, propertyId, valueHandle); return; }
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
        if (p == null)
        {
            FerroNative.SetStr16(handle, propertyId, s);
            return;
        }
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
        if (p == null) { FerroNative.AddChild(parent, child); return; }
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
        if (p == null) { FerroNative.RemoveChild(parent, child); return; }
        Unsafe.WriteUnaligned(p, OpRemoveChild);
        Unsafe.WriteUnaligned(p + 2, (ushort)0);
        Unsafe.WriteUnaligned(p + 4, 24u);
        Unsafe.WriteUnaligned(p + 8, parent);
        Unsafe.WriteUnaligned(p + 16, child);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueSetSolidBrush(ulong handle, int propSlot, uint argb, bool isNull = false)
    {
        var p = Reserve(24);
        if (p == null) { FerroNative.Api->SetSolidBrush(handle, propSlot, argb, isNull ? (byte)1 : (byte)0); return; }
        Unsafe.WriteUnaligned(p, OpSetSolidBrush);
        Unsafe.WriteUnaligned(p + 2, isNull ? (ushort)1 : (ushort)0);
        Unsafe.WriteUnaligned(p + 4, 24u);
        Unsafe.WriteUnaligned(p + 8, handle);
        Unsafe.WriteUnaligned(p + 16, propSlot);
        Unsafe.WriteUnaligned(p + 20, argb);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueSetTransform(ulong handle, double tx, double ty, double angleDeg, double sx, double sy)
    {
        var p = Reserve(56);
        if (p == null) { FerroNative.Api->SetTransform(handle, tx, ty, angleDeg, sx, sy); return; }
        Unsafe.WriteUnaligned(p, OpSetTransform);
        Unsafe.WriteUnaligned(p + 2, (ushort)0);
        Unsafe.WriteUnaligned(p + 4, 56u);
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
        Unsafe.WriteUnaligned(p, OpPanelInsertChild);
        Unsafe.WriteUnaligned(p + 2, (ushort)0);
        Unsafe.WriteUnaligned(p + 4, 32u);
        Unsafe.WriteUnaligned(p + 8, parent);
        Unsafe.WriteUnaligned(p + 16, child);
        Unsafe.WriteUnaligned(p + 24, index);
        Unsafe.WriteUnaligned(p + 28, 0);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueuePanelMoveChild(ulong parent, int oldIndex, int newIndex)
    {
        var p = Reserve(24);
        if (p == null) { FerroNative.Api->PanelMoveChild(parent, oldIndex, newIndex); return; }
        Unsafe.WriteUnaligned(p, OpPanelMoveChild);
        Unsafe.WriteUnaligned(p + 2, (ushort)0);
        Unsafe.WriteUnaligned(p + 4, 24u);
        Unsafe.WriteUnaligned(p + 8, parent);
        Unsafe.WriteUnaligned(p + 16, oldIndex);
        Unsafe.WriteUnaligned(p + 20, newIndex);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueuePanelClear(ulong parent)
    {
        var p = Reserve(16);
        if (p == null) { FerroNative.Api->PanelClear(parent); return; }
        Unsafe.WriteUnaligned(p, OpPanelClear);
        Unsafe.WriteUnaligned(p + 2, (ushort)0);
        Unsafe.WriteUnaligned(p + 4, 16u);
        Unsafe.WriteUnaligned(p + 8, parent);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueCanvasSetPos(ulong child, double left, double top)
    {
        var p = Reserve(32);
        if (p == null) { FerroNative.Api->CanvasSetPos(child, left, top); return; }
        Unsafe.WriteUnaligned(p, OpCanvasSetPos);
        Unsafe.WriteUnaligned(p + 2, (ushort)0);
        Unsafe.WriteUnaligned(p + 4, 32u);
        Unsafe.WriteUnaligned(p + 8, child);
        Unsafe.WriteUnaligned(p + 16, left);
        Unsafe.WriteUnaligned(p + 24, top);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueGridSetCell(ulong child, int row, int col, int rowSpan, int colSpan)
    {
        var p = Reserve(32);
        if (p == null) { FerroNative.Api->GridSetCell(child, row, col, rowSpan, colSpan); return; }
        Unsafe.WriteUnaligned(p, OpGridSetCell);
        Unsafe.WriteUnaligned(p + 2, (ushort)0);
        Unsafe.WriteUnaligned(p + 4, 32u);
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
        Unsafe.WriteUnaligned(p, OpSetScrollOffset);
        Unsafe.WriteUnaligned(p + 2, (ushort)0);
        Unsafe.WriteUnaligned(p + 4, 32u);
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
        Unsafe.WriteUnaligned(p, add ? OpStyleClassAdd : OpStyleClassRemove);
        Unsafe.WriteUnaligned(p + 2, (ushort)0);
        Unsafe.WriteUnaligned(p + 4, size);
        Unsafe.WriteUnaligned(p + 8, handle);
        int written = Encoding.UTF8.GetBytes(className, new Span<byte>(p + 24, maxBytes));
        Unsafe.WriteUnaligned(p + 16, (uint)written);
        Unsafe.WriteUnaligned(p + 20, 0u);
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
        Unsafe.WriteUnaligned(p, OpPseudoClassSet);
        Unsafe.WriteUnaligned(p + 2, active ? (ushort)1 : (ushort)0);
        Unsafe.WriteUnaligned(p + 4, size);
        Unsafe.WriteUnaligned(p + 8, handle);
        int written = Encoding.UTF8.GetBytes(pseudoClass, new Span<byte>(p + 24, maxBytes));
        Unsafe.WriteUnaligned(p + 16, (uint)written);
        Unsafe.WriteUnaligned(p + 20, 0u);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawRect(long ctx, double x, double y, double w, double h, uint fillArgb, uint strokeArgb, double thickness)
    {
        var p = Reserve(64);
        if (p == null) { FerroNative.DrawRect(ctx, x, y, w, h, 0, 0, fillArgb, strokeArgb, thickness); return; }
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
    public void EnqueueDrawRoundedRect(long ctx, double x, double y, double w, double h, double rx, double ry, uint fillArgb, uint strokeArgb, double thickness)
    {
        var p = Reserve(80);
        if (p == null) { FerroNative.DrawRect(ctx, x, y, w, h, rx, ry, fillArgb, strokeArgb, thickness); return; }
        Unsafe.WriteUnaligned(p, OpDrawRoundedRect);
        Unsafe.WriteUnaligned(p + 2, (ushort)0);
        Unsafe.WriteUnaligned(p + 4, 80u);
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
