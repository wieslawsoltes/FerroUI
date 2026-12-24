using System;
using System.Collections.Concurrent;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Threading;

namespace FerroUI.Avalonia.Interop;

/// <summary>
/// Reusable shared-memory 8-byte record frame encoder that writes an entire FerroUI
/// retained tree description in managed memory and commits in one `ferro_frame_commit_bytes` call.
/// </summary>
public sealed unsafe class FerroSharedFrameBuffer
{
    private const uint OpOpen = 1;
    private const uint OpClose = 2;
    private const uint OpNumber = 4;
    private const uint OpInteger = 5;
    private const uint OpBool = 6;
    private const uint OpOn = 7;
    private const uint OpText16 = 8;
    private const uint OpMemo = 10;
    private const uint OpReuse = 11;
    private const uint OpBind = 12;

    private byte[] _buffer;
    private int _pos;

    public FerroSharedFrameBuffer(int initialCapacity = 16384)
    {
        _buffer = new byte[Math.Max(4096, (initialCapacity + 7) & ~7)];
    }

    public int ByteLength => _pos;

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void Reset() => _pos = 0;

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private void Ensure(int bytes)
    {
        if (_pos + bytes <= _buffer.Length) return;
        int next = _buffer.Length * 2;
        while (next < _pos + bytes) next *= 2;
        Array.Resize(ref _buffer, next);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void Open(long typeId, long key = 0)
    {
        Ensure(24);
        ref byte b = ref MemoryMarshal.GetArrayDataReference(_buffer);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos), OpOpen);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 4), 24u);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 8), typeId);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 16), key);
        _pos += 24;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void Close()
    {
        Ensure(8);
        ref byte b = ref MemoryMarshal.GetArrayDataReference(_buffer);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos), OpClose);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 4), 8u);
        _pos += 8;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void Number(long propertyId, double value)
    {
        Ensure(24);
        ref byte b = ref MemoryMarshal.GetArrayDataReference(_buffer);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos), OpNumber);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 4), 24u);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 8), propertyId);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 16), value);
        _pos += 24;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void Integer(long propertyId, long value)
    {
        Ensure(24);
        ref byte b = ref MemoryMarshal.GetArrayDataReference(_buffer);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos), OpInteger);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 4), 24u);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 8), propertyId);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 16), value);
        _pos += 24;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void Bool(long propertyId, bool value)
    {
        Ensure(24);
        ref byte b = ref MemoryMarshal.GetArrayDataReference(_buffer);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos), OpBool);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 4), 24u);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 8), propertyId);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 16), value ? 1L : 0L);
        _pos += 24;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void Text16(long propertyId, string? text)
    {
        var s = text ?? string.Empty;
        int units = s.Length;
        int byteLen = units * 2;
        int size = (24 + byteLen + 7) & ~7;
        Ensure(size);
        ref byte b = ref MemoryMarshal.GetArrayDataReference(_buffer);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos), OpText16);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 4), (uint)size);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 8), propertyId);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 16), (long)units);
        if (units > 0)
        {
            MemoryMarshal.AsBytes(s.AsSpan()).CopyTo(_buffer.AsSpan(_pos + 24, byteLen));
        }
        int pad = size - (24 + byteLen);
        if (pad > 0)
        {
            _buffer.AsSpan(_pos + 24 + byteLen, pad).Clear();
        }
        _pos += size;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void Bind(long propertyId, int signalSlot)
    {
        Ensure(24);
        ref byte b = ref MemoryMarshal.GetArrayDataReference(_buffer);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos), OpBind);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 4), 24u);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 8), propertyId);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 16), (long)signalSlot);
        _pos += 24;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void Memo(ulong version, long tagBase = 0)
    {
        Ensure(24);
        ref byte b = ref MemoryMarshal.GetArrayDataReference(_buffer);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos), OpMemo);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 4), 24u);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 8), version);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 16), tagBase);
        _pos += 24;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public bool TryReuse(ulong rootHandle, long key, ulong version, long tagBase = 0)
    {
        if (FerroNative.Api->FrameReuse(rootHandle, key, unchecked((long)version), tagBase) == 0)
            return false;
        Ensure(32);
        ref byte b = ref MemoryMarshal.GetArrayDataReference(_buffer);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos), OpReuse);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 4), 32u);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 8), key);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 16), version);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 24), tagBase);
        _pos += 32;
        return true;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void On(long eventId, long tag, long valuePropertyId = 0)
    {
        Ensure(32);
        ref byte b = ref MemoryMarshal.GetArrayDataReference(_buffer);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos), OpOn);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 4), 32u);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 8), eventId);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 16), tag);
        Unsafe.WriteUnaligned(ref Unsafe.Add(ref b, _pos + 24), valuePropertyId);
        _pos += 32;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void Commit(ulong rootHandle)
    {
        try
        {
            fixed (byte* ptr = _buffer)
            {
                FerroNative.Check(FerroNative.Api->FrameCommitBytes(rootHandle, ptr, _pos));
            }
        }
        finally
        {
            _pos = 0;
        }
    }
}

/// <summary>
/// Single `[UnmanagedCallersOnly]` event dispatcher trampoline backed by a flat managed
/// slot table (zero per-subscription `GCHandle` allocation, thread-safe, double-dispose safe).
/// </summary>
public static unsafe class FerroDispatcher
{
    private static readonly Lock s_lock = new();
    private static Action<ulong, long>?[] _handlers = new Action<ulong, long>?[256];
    private static long[] _subIds = new long[256];
    private static int[] _freeSlots = new int[256];
    private static int _freeCount;
    private static int _nextSlot = 1;
    private static volatile bool _installed;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static long OnNativeEvent(long token, ulong sender, long arg)
    {
        try
        {
            int idx = (int)token;
            var arr = Volatile.Read(ref _handlers);
            if ((uint)idx < (uint)arr.Length)
            {
                Volatile.Read(ref arr[idx])?.Invoke(sender, arg);
            }
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine($"FerroUI.Avalonia event handler error: {ex.Message}");
        }
        return 0;
    }

    public static void EnsureInstalled()
    {
        if (_installed || !FerroNative.IsAvailable) return;
        lock (s_lock)
        {
            if (_installed) return;
            FerroNative.EnsureUiInitialized();
            FerroNative.Check(FerroNative.Api->FrameDispatcher((void*)(delegate* unmanaged[Cdecl]<long, ulong, long, long>)&OnNativeEvent));
            _installed = true;
        }
    }

    public static FerroEventSubscription Subscribe(ulong handle, long eventId, Action<ulong, long> handler)
    {
        EnsureInstalled();
        int slot;
        lock (s_lock)
        {
            if (_freeCount > 0)
            {
                slot = _freeSlots[--_freeCount];
            }
            else
            {
                slot = _nextSlot++;
                if (slot >= _handlers.Length)
                {
                    int newLen = _handlers.Length * 2;
                    var grown = new Action<ulong, long>?[newLen];
                    Array.Copy(_handlers, grown, _handlers.Length);
                    var grownIds = new long[newLen];
                    Array.Copy(_subIds, grownIds, _subIds.Length);
                    _subIds = grownIds;
                    Volatile.Write(ref _handlers, grown);
                }
            }
            Volatile.Write(ref _handlers[slot], handler);
            _subIds[slot] = -1; // reserved pending native SubscribeDispatch
        }
        var subId = FerroNative.Api->SubscribeDispatch(handle, eventId, slot);
        if (subId <= 0)
        {
            lock (s_lock)
            {
                Volatile.Write(ref _handlers[slot], null);
                _subIds[slot] = 0;
                ReleaseSlotLocked(slot);
            }
            FerroNative.Check((int)subId);
        }
        lock (s_lock)
        {
            if ((uint)slot < (uint)_subIds.Length && _subIds[slot] == -1)
                _subIds[slot] = subId;
        }
        return new FerroEventSubscription(subId, slot);
    }

    internal static void Unsubscribe(long subId, int slot)
    {
        if (subId <= 0) return;
        bool owned;
        lock (s_lock)
        {
            owned = (uint)slot < (uint)_handlers.Length && _subIds[slot] == subId;
            if (owned)
            {
                // Detach callback immediately so no further events fire; keep slot reserved
                // until native Unsubscribe completes on the UI thread to prevent ABA reuse!
                Volatile.Write(ref _handlers[slot], null);
                _subIds[slot] = -2;
            }
        }
        if (!owned) return;
        if (FerroNative.IsAvailable)
        {
            if (FerroNative.IsUiThread)
            {
                CompleteUnsubscribeOnUi(subId, slot);
            }
            else
            {
                FerroNative.PostToUiThread(() => CompleteUnsubscribeOnUi(subId, slot));
            }
        }
        else
        {
            ReleaseSlotAfterUnsub(slot);
        }
    }

    private static void CompleteUnsubscribeOnUi(long subId, int slot)
    {
        try
        {
            if (FerroNative.IsAvailable)
                FerroNative.Api->Unsubscribe(subId);
        }
        finally
        {
            ReleaseSlotAfterUnsub(slot);
        }
    }

    private static void ReleaseSlotAfterUnsub(int slot)
    {
        lock (s_lock)
        {
            if ((uint)slot < (uint)_subIds.Length && _subIds[slot] == -2)
            {
                _subIds[slot] = 0;
                ReleaseSlotLocked(slot);
            }
        }
    }

    private static void ReleaseSlotLocked(int slot)
    {
        if (_freeCount >= _freeSlots.Length)
            Array.Resize(ref _freeSlots, _freeSlots.Length * 2);
        _freeSlots[_freeCount++] = slot;
    }
}

public readonly struct FerroEventSubscription : IDisposable
{
    private readonly long _subId;
    private readonly int _slot;

    internal FerroEventSubscription(long subId, int slot)
    {
        _subId = subId;
        _slot = slot;
    }

    public void Dispose() => FerroDispatcher.Unsubscribe(_subId, _slot);
}

/// <summary>
/// Bidirectional GC-safe handle bridge (`ulong <-> WeakReference<object>`) with deferred
/// UI-thread handle release so .NET finalizers never violate FerroUI's UI-thread invariant.
/// </summary>
public static unsafe class FerroHandleRegistry
{
    private static readonly ConcurrentDictionary<ulong, WeakReference<object>> s_live = new();
    private static readonly ConcurrentQueue<ulong> s_pendingRelease = new();
    private static int s_drainPosted;

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void Register(ulong handle, object managed)
    {
        if (handle != 0)
            s_live[handle] = new WeakReference<object>(managed);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static bool TryGet(ulong handle, out object? managed)
    {
        managed = null;
        return handle != 0 && s_live.TryGetValue(handle, out var wr) && wr.TryGetTarget(out managed);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void ScheduleRelease(ulong handle)
    {
        if (handle == 0) return;
        s_live.TryRemove(handle, out _);
        FerroNative.RemoveScrollCallbackForHandle(handle);
        if (FerroNative.IsUiThread)
        {
            // Flush any ring records that still reference this handle before releasing it!
            FerroSharedRing.FlushIfPending();
            var api = FerroNative.Api;
            api->ReleaseTransformCache(handle);
            api->Release(handle);
        }
        else
        {
            s_pendingRelease.Enqueue(handle);
            if (FerroNative.IsAvailable && Interlocked.Exchange(ref s_drainPosted, 1) == 0)
            {
                FerroNative.PostToUiThread(DrainFromPost);
            }
        }
    }

    private static void DrainFromPost()
    {
        Interlocked.Exchange(ref s_drainPosted, 0);
        DrainPendingReleases();
        // Re-check in case handles arrived between final dequeue and clearing the flag
        if (!s_pendingRelease.IsEmpty && Interlocked.Exchange(ref s_drainPosted, 1) == 0)
        {
            DrainPendingReleases();
            Interlocked.Exchange(ref s_drainPosted, 0);
        }
    }

    public static int DrainPendingReleases()
    {
        if (s_pendingRelease.IsEmpty || !FerroNative.IsUiThread)
            return 0;
        FerroSharedRing.FlushIfPending();
        int count = 0;
        var api = FerroNative.Api;
        if (FerroNative.HasV4)
        {
            ulong* batch = stackalloc ulong[64];
            while (true)
            {
                int n = 0;
                while (n < 64 && s_pendingRelease.TryDequeue(out var h))
                    batch[n++] = h;
                if (n == 0) break;
                api->BatchRelease(batch, n);
                count += n;
            }
            return count;
        }
        while (s_pendingRelease.TryDequeue(out var h))
        {
            api->ReleaseTransformCache(h);
            api->Release(h);
            count++;
        }
        return count;
    }
}
