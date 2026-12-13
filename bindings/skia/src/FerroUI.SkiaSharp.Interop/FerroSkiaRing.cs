using System;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

namespace FerroUI.SkiaSharp.Interop;

/// <summary>
/// Thread-local pinned shared-memory Skia command ring v2 encoder (`0x534B4942`, `'SKIB'`).
/// - Direct `byte* _cur` / `_end` cursor (zero index arithmetic in the hot path).
/// - 1 MB default shared-memory ring (eliminates mid-frame flush splits on 20k+ op workloads).
/// - Compact 4-byte headers (`[u8 op, u8 flags, u16 size_words]` + extended escape for >256 KB).
/// - Paint delta compression: `FlagReuseLastPaint` (0 B), `FlagColorOnly` (4 B ARGB delta!),
///   `FlagNoPaint` (0 B), `FlagNativePaint` (8 B), or full 16 B inline POD.
/// - Zero-cost peephole fusion: `Save + Translate` (12 B) and `Save + Translate + Rotate` (16 B).
/// - Single-pass ASCII fast path for text encoding and zero-alloc raw-path / polyline / glyph streaming.
/// </summary>
public sealed unsafe class FerroSkiaRing
{
    public const uint LayoutV2 = 0x534B_4942u;
    public const uint DefaultCapacity = 1024u * 1024u;

    public const byte FlagNativePaint = 0x80;
    public const byte FlagReuseLastPaint = 0x40;
    public const byte FlagColorOnly = 0x20;
    public const byte FlagNoPaint = 0x10;

    public const byte OpClear = 1;
    public const byte OpSave = 2;
    public const byte OpSaveLayer = 3;
    public const byte OpRestore = 4;
    public const byte OpRestoreToCount = 5;
    public const byte OpTranslate = 6;
    public const byte OpScale = 7;
    public const byte OpRotateOrigin = 8;
    public const byte OpSkew = 9;
    public const byte OpConcatM33 = 10;
    public const byte OpSetMatrixM33 = 11;
    public const byte OpResetMatrix = 12;
    public const byte OpClipRect = 13;
    public const byte OpClipRRect = 14;
    public const byte OpClipPath = 15;
    public const byte OpDrawColor = 16;
    public const byte OpDrawRect = 17;
    public const byte OpDrawRoundRect = 18;
    public const byte OpDrawRRectRadii = 19;
    public const byte OpDrawOval = 20;
    public const byte OpDrawCircle = 21;
    public const byte OpDrawLine = 22;
    public const byte OpDrawArc = 23;
    public const byte OpDrawPoints = 24;
    public const byte OpDrawPolyline = 25;
    public const byte OpDrawPath = 26;
    public const byte OpDrawImageAt = 27;
    public const byte OpDrawImageRect = 28;
    public const byte OpDrawTextUtf8 = 29;
    public const byte OpDrawTextBlob = 30;
    public const byte OpDrawPicture = 31;
    public const byte OpDrawRegion = 32;
    public const byte OpDrawPaint = 33;
    public const byte OpDrawBitmap = 34;
    public const byte OpDrawBitmapRect = 35;
    public const byte OpRotatePivot = 36;
    public const byte OpSaveTranslate = 37;
    public const byte OpSaveTranslateRotate = 38;
    public const byte OpDrawRawPath = 39;
    public const byte OpDrawDRRect = 40;
    public const byte OpClipRegion = 41;
    public const byte OpDrawVertices = 42;
    public const byte OpDrawGlyphs = 43;
    public const byte OpDrawSurface = 44;
    public const byte OpSaveTranslateScale = 45;

    private const uint MaxCompactBytes = 65535u * 4u;

    [ThreadStatic]
    private static FerroSkiaRing? s_current;

    private readonly FerroSkiaRingNative* _ring;
    private byte* _buf;
    private byte* _cur;
    private byte* _end;
    private uint _cap;
    private void* _activeCanvas;
    private bool _hasNativeRefs;
    private FerroSkiaInlinePaintNative _lastPod;
    private bool _hasLastPod;
    // Peephole transform fusion state (Save -> SaveTranslate -> SaveTranslateRotate)
    private byte* _lastOpPtr;
    private byte _lastOp;
    private readonly System.Collections.Generic.List<object> _retained = new(64);

    private FerroSkiaRing(FerroSkiaRingNative* ring)
    {
        _ring = ring;
        _buf = ring->Buffer;
        _cap = ring->Capacity;
        _cur = _buf;
        _end = _buf + _cap;
        _activeCanvas = null;
        _hasNativeRefs = false;
        _hasLastPod = false;
        _lastOpPtr = null;
        _lastOp = 0;
    }

    public static FerroSkiaRing Current
    {
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        get
        {
            var r = s_current;
            if (r != null) return r;
            return InitThreadRing(DefaultCapacity);
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void Retain(object? obj)
    {
        if (obj != null)
            _retained.Add(obj);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void FlushCurrentIfNativeRefs()
    {
        var r = s_current;
        if (r != null && r._hasNativeRefs && r._cur != r._buf)
            r.FlushCore();
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static long FlushCurrentIfCanvas(void* canvas)
    {
        var r = s_current;
        if (r != null && r._cur != r._buf && r._activeCanvas == canvas)
            return r.FlushCore();
        return 0;
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static FerroSkiaRing InitThreadRing(uint capacity)
    {
        var native = FerroSkiaNative.Api->RingInit(capacity);
        if (native == null || native->Buffer == null || native->Layout != LayoutV2)
            throw new InvalidOperationException("Failed to initialize FerroSkiaRing v2 (native C ABI v3 required).");
        var inst = new FerroSkiaRing(native);
        s_current = inst;
        return inst;
    }

    public ulong TotalFlushes => _ring != null ? *_ring->FlushCount : 0;
    public ulong TotalOps => _ring != null ? *_ring->OpCount : 0;
    public uint PendingBytes => (uint)(_cur - _buf);
    public uint Capacity => _cap;

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public long Flush()
    {
        if (_cur == _buf || _activeCanvas == null)
            return 0;
        return FlushCore();
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public long FlushIfCanvas(void* canvas)
    {
        if (_cur != _buf && _activeCanvas == canvas)
            return FlushCore();
        return 0;
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private long FlushCore()
    {
        var target = _activeCanvas;
        uint bytes = (uint)(_cur - _buf);
        _cur = _buf;
        _hasNativeRefs = false;
        _hasLastPod = false;
        _lastOp = 0;
        _lastOpPtr = null;
        try
        {
            if (bytes == 0 || target == null)
                return 0;
            Volatile.Write(ref *_ring->WritePos, bytes);
            return FerroSkiaNative.Api->RingFlush(target);
        }
        finally
        {
            if (_retained.Count > 0)
                _retained.Clear();
            if (_cur == _buf && _ring != null)
            {
                _buf = _ring->Buffer;
                _cap = _ring->Capacity;
                _cur = _buf;
                _end = _buf + _cap;
            }
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private byte* Reserve(void* canvas, uint sizeAligned)
    {
        byte* cur = _cur;
        if (_activeCanvas == canvas && (nuint)(_end - cur) >= sizeAligned)
        {
            _cur = cur + sizeAligned;
            _lastOp = 0;
            return cur;
        }
        return ReserveSlow(canvas, sizeAligned);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private byte* ReserveSlow(void* canvas, uint sizeAligned)
    {
        if (_activeCanvas != canvas)
        {
            if (_cur != _buf && _activeCanvas != null)
                FlushCore();
            _activeCanvas = canvas;
            _hasLastPod = false;
            _lastOp = 0;
        }
        if (sizeAligned > _cap)
            return null;
        int retries = 0;
        while ((nuint)(_end - _cur) < sizeAligned)
        {
            if (retries++ >= 4)
                return null;
            if (_cur != _buf)
                FlushCore();
            if (sizeAligned > _cap)
                return null;
        }
        byte* ptr = _cur;
        _cur = ptr + sizeAligned;
        _lastOp = 0;
        return ptr;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static void WriteHeader(byte* p, byte op, byte flags, uint sizeBytes)
    {
        Unsafe.WriteUnaligned(p, (uint)op | ((uint)flags << 8) | ((sizeBytes >> 2) << 16));
    }

    /// <summary>
    /// Writes a compact 4B header when `totalBytes &lt;= MaxCompactBytes`, or an 8B extended
    /// header (`size_words == 0`, followed by `u32 totalBytes`) for huge variable payloads.
    /// Returns the pointer where payload starts.
    /// </summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static byte* WriteVariableHeader(byte* p, byte op, byte flags, uint totalBytes, bool extended)
    {
        if (!extended)
        {
            Unsafe.WriteUnaligned(p, (uint)op | ((uint)flags << 8) | ((totalBytes >> 2) << 16));
            return p + 4;
        }
        Unsafe.WriteUnaligned(p, (uint)op | ((uint)flags << 8));
        Unsafe.WriteUnaligned(p + 4, totalBytes);
        return p + 8;
    }

    /// <summary>
    /// Fast inline-paint reservation: selects `FlagReuseLastPaint` (0 B), `FlagColorOnly` (4 B),
    /// or full 16 B inline POD with ZERO native-paint branch.
    /// </summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private byte* ReserveInline(void* canvas, uint baseWithHeader, in FerroSkiaInlinePaintNative pod, out byte flags, out uint totalSize)
    {
        uint paintSize;
        if (_activeCanvas == canvas && _hasLastPod)
        {
            if (_lastPod.NonColorEquals(in pod))
            {
                if (_lastPod.Color == pod.Color)
                {
                    flags = FlagReuseLastPaint;
                    paintSize = 0u;
                }
                else
                {
                    flags = FlagColorOnly;
                    paintSize = 4u;
                }
            }
            else
            {
                flags = 0;
                paintSize = 16u;
            }
        }
        else
        {
            flags = 0;
            paintSize = 16u;
        }

        totalSize = baseWithHeader + paintSize;
        byte* cur = _cur;
        if (_activeCanvas == canvas && (nuint)(_end - cur) >= totalSize)
        {
            _cur = cur + totalSize;
            _lastOp = 0;
            return cur;
        }
        return ReserveInlineSlow(canvas, baseWithHeader, ref flags, ref totalSize);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private byte* ReserveInlineSlow(void* canvas, uint baseWithHeader, ref byte flags, ref uint totalSize)
    {
        if (_activeCanvas != canvas)
        {
            if (_cur != _buf && _activeCanvas != null)
                FlushCore();
            _activeCanvas = canvas;
            _hasLastPod = false;
            _lastOp = 0;
            if ((flags & (FlagReuseLastPaint | FlagColorOnly)) != 0)
            {
                flags = 0;
                totalSize = baseWithHeader + 16u;
            }
        }
        int retries = 0;
        while ((nuint)(_end - _cur) < totalSize)
        {
            if (retries++ >= 4)
                return null;
            if (_cur != _buf)
                FlushCore();
            if ((flags & (FlagReuseLastPaint | FlagColorOnly)) != 0)
            {
                flags = 0;
                totalSize = baseWithHeader + 16u;
            }
            if (totalSize > _cap)
                return null;
        }
        byte* ptr = _cur;
        _cur = ptr + totalSize;
        _lastOp = 0;
        return ptr;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private void WriteInlinePayload(byte* dst, byte flags, in FerroSkiaInlinePaintNative pod)
    {
        if (flags == FlagReuseLastPaint)
            return;
        if (flags == FlagColorOnly)
        {
            Unsafe.WriteUnaligned(dst, pod.Color);
            _lastPod.Color = pod.Color;
        }
        else
        {
            Unsafe.WriteUnaligned(dst, pod);
            _lastPod = pod;
            _hasLastPod = true;
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private byte* ReserveWithPaint(void* canvas, uint baseWithHeader, in FerroSkiaInlinePaintNative pod, void* nativePaint, out byte flags, out uint totalSize)
    {
        if (nativePaint == null)
            return ReserveInline(canvas, baseWithHeader, in pod, out flags, out totalSize);
        flags = FlagNativePaint;
        totalSize = baseWithHeader + 8u;
        return Reserve(canvas, totalSize);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private byte* ReserveWithOptionalPaint(void* canvas, uint baseWithHeader, bool hasPaint, in FerroSkiaInlinePaintNative pod, void* nativePaint, out byte flags, out uint totalSize)
    {
        if (!hasPaint)
        {
            flags = FlagNoPaint;
            totalSize = baseWithHeader;
            return Reserve(canvas, totalSize);
        }
        if (nativePaint == null)
            return ReserveInline(canvas, baseWithHeader, in pod, out flags, out totalSize);
        flags = FlagNativePaint;
        totalSize = baseWithHeader + 8u;
        return Reserve(canvas, totalSize);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private void WritePaintPayload(byte* dst, byte flags, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        if ((flags & (FlagReuseLastPaint | FlagNoPaint)) != 0)
            return;
        if (flags == FlagColorOnly)
        {
            Unsafe.WriteUnaligned(dst, pod.Color);
            _lastPod.Color = pod.Color;
        }
        else if (flags == FlagNativePaint)
        {
            _hasNativeRefs = true;
            Unsafe.WriteUnaligned(dst, (ulong)nativePaint);
        }
        else
        {
            Unsafe.WriteUnaligned(dst, pod);
            _lastPod = pod;
            _hasLastPod = true;
        }
    }

    // ---- State, Transform & Clip Opcodes -------------------------------------------------------

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueClear(void* canvas, uint argb)
    {
        byte* p = Reserve(canvas, 8);
        WriteHeader(p, OpClear, 0, 8);
        Unsafe.WriteUnaligned(p + 4, argb);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueSave(void* canvas)
    {
        byte* p = Reserve(canvas, 4);
        WriteHeader(p, OpSave, 0, 4);
        _lastOpPtr = p;
        _lastOp = OpSave;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueSaveLayer(void* canvas, bool hasBounds, float l, float t, float r, float b, bool hasPaint, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithOptionalPaint(canvas, 24, hasPaint, in pod, nativePaint, out byte flags, out uint size);
        WriteHeader(p, OpSaveLayer, flags, size);
        Unsafe.WriteUnaligned(p + 4, hasBounds ? 1u : 0u);
        Unsafe.WriteUnaligned(p + 8, l);
        Unsafe.WriteUnaligned(p + 12, t);
        Unsafe.WriteUnaligned(p + 16, r);
        Unsafe.WriteUnaligned(p + 20, b);
        WritePaintPayload(p + 24, flags, in pod, nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueRestore(void* canvas)
    {
        byte* p = Reserve(canvas, 4);
        WriteHeader(p, OpRestore, 0, 4);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueRestoreToCount(void* canvas, int count)
    {
        byte* p = Reserve(canvas, 8);
        WriteHeader(p, OpRestoreToCount, 0, 8);
        Unsafe.WriteUnaligned(p + 4, count);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueTranslate(void* canvas, float dx, float dy)
    {
        // Peephole fuse `Save` + `Translate(dx, dy)` -> single 12-byte `OpSaveTranslate`!
        if (_lastOp == OpSave && _activeCanvas == canvas && (nuint)(_end - _cur) >= 8u)
        {
            byte* prev = _lastOpPtr;
            _cur = prev + 12;
            WriteHeader(prev, OpSaveTranslate, 0, 12);
            Unsafe.WriteUnaligned(prev + 4, dx);
            Unsafe.WriteUnaligned(prev + 8, dy);
            _lastOp = OpSaveTranslate;
            return;
        }
        byte* p = Reserve(canvas, 12);
        WriteHeader(p, OpTranslate, 0, 12);
        Unsafe.WriteUnaligned(p + 4, dx);
        Unsafe.WriteUnaligned(p + 8, dy);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueScale(void* canvas, float sx, float sy)
    {
        // Peephole fuse `SaveTranslate` + `Scale(sx, sy)` -> single 20-byte `OpSaveTranslateScale`!
        if (_lastOp == OpSaveTranslate && _activeCanvas == canvas && (nuint)(_end - _cur) >= 8u)
        {
            byte* prev = _lastOpPtr;
            _cur = prev + 20;
            Unsafe.WriteUnaligned(prev, (uint)OpSaveTranslateScale | (5u << 16));
            Unsafe.WriteUnaligned(prev + 12, sx);
            Unsafe.WriteUnaligned(prev + 16, sy);
            _lastOp = 0;
            return;
        }
        byte* p = Reserve(canvas, 12);
        WriteHeader(p, OpScale, 0, 12);
        Unsafe.WriteUnaligned(p + 4, sx);
        Unsafe.WriteUnaligned(p + 8, sy);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueRotateOrigin(void* canvas, float deg)
    {
        // Peephole fuse `SaveTranslate` + `Rotate(deg)` -> single 16-byte `OpSaveTranslateRotate`!
        if (_lastOp == OpSaveTranslate && _activeCanvas == canvas && (nuint)(_end - _cur) >= 4u)
        {
            byte* prev = _lastOpPtr;
            _cur = prev + 16;
            WriteHeader(prev, OpSaveTranslateRotate, 0, 16);
            Unsafe.WriteUnaligned(prev + 12, deg);
            _lastOp = 0;
            return;
        }
        byte* p = Reserve(canvas, 8);
        WriteHeader(p, OpRotateOrigin, 0, 8);
        Unsafe.WriteUnaligned(p + 4, deg);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueRotate(void* canvas, float deg, float px = 0f, float py = 0f)
    {
        if (px == 0f && py == 0f)
        {
            EnqueueRotateOrigin(canvas, deg);
            return;
        }
        byte* p = Reserve(canvas, 16);
        WriteHeader(p, OpRotatePivot, 0, 16);
        Unsafe.WriteUnaligned(p + 4, deg);
        Unsafe.WriteUnaligned(p + 8, px);
        Unsafe.WriteUnaligned(p + 12, py);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueSkew(void* canvas, float sx, float sy)
    {
        byte* p = Reserve(canvas, 12);
        WriteHeader(p, OpSkew, 0, 12);
        Unsafe.WriteUnaligned(p + 4, sx);
        Unsafe.WriteUnaligned(p + 8, sy);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueMatrix(void* canvas, byte op, ReadOnlySpan<float> m9)
    {
        byte* p = Reserve(canvas, 40);
        WriteHeader(p, op, 0, 40);
        fixed (float* src = m9)
            Buffer.MemoryCopy(src, p + 4, 36, 36);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueResetMatrix(void* canvas)
    {
        byte* p = Reserve(canvas, 4);
        WriteHeader(p, OpResetMatrix, 0, 4);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueClipRect(void* canvas, float l, float t, float r, float b, byte clipOp, bool antialias)
    {
        byte* p = Reserve(canvas, 24);
        WriteHeader(p, OpClipRect, 0, 24);
        Unsafe.WriteUnaligned(p + 4, l);
        Unsafe.WriteUnaligned(p + 8, t);
        Unsafe.WriteUnaligned(p + 12, r);
        Unsafe.WriteUnaligned(p + 16, b);
        p[20] = clipOp;
        p[21] = antialias ? (byte)1 : (byte)0;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueClipRRect(void* canvas, float l, float t, float r, float b, ReadOnlySpan<float> radii8, byte clipOp, bool antialias)
    {
        byte* p = Reserve(canvas, 56);
        WriteHeader(p, OpClipRRect, 0, 56);
        Unsafe.WriteUnaligned(p + 4, l);
        Unsafe.WriteUnaligned(p + 8, t);
        Unsafe.WriteUnaligned(p + 12, r);
        Unsafe.WriteUnaligned(p + 16, b);
        fixed (float* rad = radii8)
            Buffer.MemoryCopy(rad, p + 20, 32, 32);
        p[52] = clipOp;
        p[53] = antialias ? (byte)1 : (byte)0;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueClipPath(void* canvas, void* pathPtr, byte clipOp, bool antialias)
    {
        byte* p = Reserve(canvas, 16);
        _hasNativeRefs = true;
        WriteHeader(p, OpClipPath, 0, 16);
        Unsafe.WriteUnaligned(p + 4, (ulong)pathPtr);
        p[12] = clipOp;
        p[13] = antialias ? (byte)1 : (byte)0;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueClipRegion(void* canvas, void* rgnPtr, uint clipOp)
    {
        byte* p = Reserve(canvas, 16);
        _hasNativeRefs = true;
        WriteHeader(p, OpClipRegion, 0, 16);
        Unsafe.WriteUnaligned(p + 4, (ulong)rgnPtr);
        Unsafe.WriteUnaligned(p + 12, clipOp);
    }

    // ---- Hot Primitive Draws (Split Inline vs Native for minimal JIT codegen!) -----------------

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawColor(void* canvas, uint argb, uint blendMode)
    {
        byte* p = Reserve(canvas, 12);
        WriteHeader(p, OpDrawColor, 0, 12);
        Unsafe.WriteUnaligned(p + 4, argb);
        Unsafe.WriteUnaligned(p + 8, blendMode);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawPaint(void* canvas, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithPaint(canvas, 4, in pod, nativePaint, out byte flags, out uint size);
        WriteHeader(p, OpDrawPaint, flags, size);
        WritePaintPayload(p + 4, flags, in pod, nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private bool NonColorMatchesLast(in FerroSkiaInlinePaintNative pod)
        => Unsafe.As<uint, ulong>(ref Unsafe.AsRef(in pod.Flags)) == Unsafe.As<uint, ulong>(ref _lastPod.Flags)
            && Unsafe.BitCast<float, uint>(pod.StrokeMiter) == Unsafe.BitCast<float, uint>(_lastPod.StrokeMiter);

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawRectInline(void* canvas, float l, float t, float r, float b, in FerroSkiaInlinePaintNative pod)
    {
        byte* cur = _cur;
        if (_activeCanvas == canvas && _hasLastPod && (nuint)(_end - cur) >= 36u)
        {
            _lastOp = 0;
            Unsafe.WriteUnaligned(cur + 4, l);
            Unsafe.WriteUnaligned(cur + 8, t);
            Unsafe.WriteUnaligned(cur + 12, r);
            Unsafe.WriteUnaligned(cur + 16, b);
            if (NonColorMatchesLast(in pod))
            {
                if (pod.Color == _lastPod.Color)
                {
                    Unsafe.WriteUnaligned(cur, (uint)OpDrawRect | ((uint)FlagReuseLastPaint << 8) | (5u << 16));
                    _cur = cur + 20;
                    return;
                }
                Unsafe.WriteUnaligned(cur, (uint)OpDrawRect | ((uint)FlagColorOnly << 8) | (6u << 16));
                Unsafe.WriteUnaligned(cur + 20, pod.Color);
                _lastPod.Color = pod.Color;
                _cur = cur + 24;
                return;
            }
            Unsafe.WriteUnaligned(cur, (uint)OpDrawRect | (9u << 16));
            Unsafe.WriteUnaligned(cur + 20, pod);
            _lastPod = pod;
            _cur = cur + 36;
            return;
        }
        EnqueueDrawRectInlineSlow(canvas, l, t, r, b, in pod);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private void EnqueueDrawRectInlineSlow(void* canvas, float l, float t, float r, float b, in FerroSkiaInlinePaintNative pod)
    {
        byte* p = ReserveInline(canvas, 20, in pod, out byte flags, out uint size);
        WriteHeader(p, OpDrawRect, flags, size);
        Unsafe.WriteUnaligned(p + 4, l);
        Unsafe.WriteUnaligned(p + 8, t);
        Unsafe.WriteUnaligned(p + 12, r);
        Unsafe.WriteUnaligned(p + 16, b);
        WriteInlinePayload(p + 20, flags, in pod);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    public void EnqueueDrawRectNative(void* canvas, float l, float t, float r, float b, void* nativePaint)
    {
        byte* p = Reserve(canvas, 28);
        _hasNativeRefs = true;
        WriteHeader(p, OpDrawRect, FlagNativePaint, 28);
        Unsafe.WriteUnaligned(p + 4, l);
        Unsafe.WriteUnaligned(p + 8, t);
        Unsafe.WriteUnaligned(p + 12, r);
        Unsafe.WriteUnaligned(p + 16, b);
        Unsafe.WriteUnaligned(p + 20, (ulong)nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawRoundRectInline(void* canvas, float l, float t, float r, float b, float rx, float ry, in FerroSkiaInlinePaintNative pod)
    {
        byte* cur = _cur;
        if (_activeCanvas == canvas && _hasLastPod && (nuint)(_end - cur) >= 44u)
        {
            _lastOp = 0;
            Unsafe.WriteUnaligned(cur + 4, l);
            Unsafe.WriteUnaligned(cur + 8, t);
            Unsafe.WriteUnaligned(cur + 12, r);
            Unsafe.WriteUnaligned(cur + 16, b);
            Unsafe.WriteUnaligned(cur + 20, rx);
            Unsafe.WriteUnaligned(cur + 24, ry);
            if (NonColorMatchesLast(in pod))
            {
                if (pod.Color == _lastPod.Color)
                {
                    Unsafe.WriteUnaligned(cur, (uint)OpDrawRoundRect | ((uint)FlagReuseLastPaint << 8) | (7u << 16));
                    _cur = cur + 28;
                    return;
                }
                Unsafe.WriteUnaligned(cur, (uint)OpDrawRoundRect | ((uint)FlagColorOnly << 8) | (8u << 16));
                Unsafe.WriteUnaligned(cur + 28, pod.Color);
                _lastPod.Color = pod.Color;
                _cur = cur + 32;
                return;
            }
            Unsafe.WriteUnaligned(cur, (uint)OpDrawRoundRect | (11u << 16));
            Unsafe.WriteUnaligned(cur + 28, pod);
            _lastPod = pod;
            _cur = cur + 44;
            return;
        }
        EnqueueDrawRoundRectInlineSlow(canvas, l, t, r, b, rx, ry, in pod);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private void EnqueueDrawRoundRectInlineSlow(void* canvas, float l, float t, float r, float b, float rx, float ry, in FerroSkiaInlinePaintNative pod)
    {
        byte* p = ReserveInline(canvas, 28, in pod, out byte flags, out uint size);
        WriteHeader(p, OpDrawRoundRect, flags, size);
        Unsafe.WriteUnaligned(p + 4, l);
        Unsafe.WriteUnaligned(p + 8, t);
        Unsafe.WriteUnaligned(p + 12, r);
        Unsafe.WriteUnaligned(p + 16, b);
        Unsafe.WriteUnaligned(p + 20, rx);
        Unsafe.WriteUnaligned(p + 24, ry);
        WriteInlinePayload(p + 28, flags, in pod);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    public void EnqueueDrawRoundRectNative(void* canvas, float l, float t, float r, float b, float rx, float ry, void* nativePaint)
    {
        byte* p = Reserve(canvas, 36);
        _hasNativeRefs = true;
        WriteHeader(p, OpDrawRoundRect, FlagNativePaint, 36);
        Unsafe.WriteUnaligned(p + 4, l);
        Unsafe.WriteUnaligned(p + 8, t);
        Unsafe.WriteUnaligned(p + 12, r);
        Unsafe.WriteUnaligned(p + 16, b);
        Unsafe.WriteUnaligned(p + 20, rx);
        Unsafe.WriteUnaligned(p + 24, ry);
        Unsafe.WriteUnaligned(p + 28, (ulong)nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawRRectRadii(void* canvas, float l, float t, float r, float b, ReadOnlySpan<float> radii8, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithPaint(canvas, 52, in pod, nativePaint, out byte flags, out uint size);
        WriteHeader(p, OpDrawRRectRadii, flags, size);
        Unsafe.WriteUnaligned(p + 4, l);
        Unsafe.WriteUnaligned(p + 8, t);
        Unsafe.WriteUnaligned(p + 12, r);
        Unsafe.WriteUnaligned(p + 16, b);
        fixed (float* rad = radii8)
            Buffer.MemoryCopy(rad, p + 20, 32, 32);
        WritePaintPayload(p + 52, flags, in pod, nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawDRRect(
        void* canvas,
        float ol, float ot, float or_, float ob, ReadOnlySpan<float> oRad,
        float il, float it, float ir, float ib, ReadOnlySpan<float> iRad,
        in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithPaint(canvas, 100, in pod, nativePaint, out byte flags, out uint size);
        WriteHeader(p, OpDrawDRRect, flags, size);
        Unsafe.WriteUnaligned(p + 4, ol);
        Unsafe.WriteUnaligned(p + 8, ot);
        Unsafe.WriteUnaligned(p + 12, or_);
        Unsafe.WriteUnaligned(p + 16, ob);
        fixed (float* orp = oRad)
            Buffer.MemoryCopy(orp, p + 20, 32, 32);
        Unsafe.WriteUnaligned(p + 52, il);
        Unsafe.WriteUnaligned(p + 56, it);
        Unsafe.WriteUnaligned(p + 60, ir);
        Unsafe.WriteUnaligned(p + 64, ib);
        fixed (float* irp = iRad)
            Buffer.MemoryCopy(irp, p + 68, 32, 32);
        WritePaintPayload(p + 100, flags, in pod, nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawOvalInline(void* canvas, float l, float t, float r, float b, in FerroSkiaInlinePaintNative pod)
    {
        byte* cur = _cur;
        if (_activeCanvas == canvas && _hasLastPod && (nuint)(_end - cur) >= 36u)
        {
            _lastOp = 0;
            Unsafe.WriteUnaligned(cur + 4, l);
            Unsafe.WriteUnaligned(cur + 8, t);
            Unsafe.WriteUnaligned(cur + 12, r);
            Unsafe.WriteUnaligned(cur + 16, b);
            if (NonColorMatchesLast(in pod))
            {
                if (pod.Color == _lastPod.Color)
                {
                    Unsafe.WriteUnaligned(cur, (uint)OpDrawOval | ((uint)FlagReuseLastPaint << 8) | (5u << 16));
                    _cur = cur + 20;
                    return;
                }
                Unsafe.WriteUnaligned(cur, (uint)OpDrawOval | ((uint)FlagColorOnly << 8) | (6u << 16));
                Unsafe.WriteUnaligned(cur + 20, pod.Color);
                _lastPod.Color = pod.Color;
                _cur = cur + 24;
                return;
            }
            Unsafe.WriteUnaligned(cur, (uint)OpDrawOval | (9u << 16));
            Unsafe.WriteUnaligned(cur + 20, pod);
            _lastPod = pod;
            _cur = cur + 36;
            return;
        }
        EnqueueDrawOvalInlineSlow(canvas, l, t, r, b, in pod);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private void EnqueueDrawOvalInlineSlow(void* canvas, float l, float t, float r, float b, in FerroSkiaInlinePaintNative pod)
    {
        byte* p = ReserveInline(canvas, 20, in pod, out byte flags, out uint size);
        WriteHeader(p, OpDrawOval, flags, size);
        Unsafe.WriteUnaligned(p + 4, l);
        Unsafe.WriteUnaligned(p + 8, t);
        Unsafe.WriteUnaligned(p + 12, r);
        Unsafe.WriteUnaligned(p + 16, b);
        WriteInlinePayload(p + 20, flags, in pod);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    public void EnqueueDrawOvalNative(void* canvas, float l, float t, float r, float b, void* nativePaint)
    {
        byte* p = Reserve(canvas, 28);
        _hasNativeRefs = true;
        WriteHeader(p, OpDrawOval, FlagNativePaint, 28);
        Unsafe.WriteUnaligned(p + 4, l);
        Unsafe.WriteUnaligned(p + 8, t);
        Unsafe.WriteUnaligned(p + 12, r);
        Unsafe.WriteUnaligned(p + 16, b);
        Unsafe.WriteUnaligned(p + 20, (ulong)nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawCircleInline(void* canvas, float cx, float cy, float radius, in FerroSkiaInlinePaintNative pod)
    {
        byte* cur = _cur;
        if (_activeCanvas == canvas && _hasLastPod && (nuint)(_end - cur) >= 32u)
        {
            _lastOp = 0;
            Unsafe.WriteUnaligned(cur + 4, cx);
            Unsafe.WriteUnaligned(cur + 8, cy);
            Unsafe.WriteUnaligned(cur + 12, radius);
            if (NonColorMatchesLast(in pod))
            {
                if (pod.Color == _lastPod.Color)
                {
                    Unsafe.WriteUnaligned(cur, (uint)OpDrawCircle | ((uint)FlagReuseLastPaint << 8) | (4u << 16));
                    _cur = cur + 16;
                    return;
                }
                Unsafe.WriteUnaligned(cur, (uint)OpDrawCircle | ((uint)FlagColorOnly << 8) | (5u << 16));
                Unsafe.WriteUnaligned(cur + 16, pod.Color);
                _lastPod.Color = pod.Color;
                _cur = cur + 20;
                return;
            }
            Unsafe.WriteUnaligned(cur, (uint)OpDrawCircle | (8u << 16));
            Unsafe.WriteUnaligned(cur + 16, pod);
            _lastPod = pod;
            _cur = cur + 32;
            return;
        }
        EnqueueDrawCircleInlineSlow(canvas, cx, cy, radius, in pod);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private void EnqueueDrawCircleInlineSlow(void* canvas, float cx, float cy, float radius, in FerroSkiaInlinePaintNative pod)
    {
        byte* p = ReserveInline(canvas, 16, in pod, out byte flags, out uint size);
        WriteHeader(p, OpDrawCircle, flags, size);
        Unsafe.WriteUnaligned(p + 4, cx);
        Unsafe.WriteUnaligned(p + 8, cy);
        Unsafe.WriteUnaligned(p + 12, radius);
        WriteInlinePayload(p + 16, flags, in pod);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    public void EnqueueDrawCircleNative(void* canvas, float cx, float cy, float radius, void* nativePaint)
    {
        byte* p = Reserve(canvas, 24);
        _hasNativeRefs = true;
        WriteHeader(p, OpDrawCircle, FlagNativePaint, 24);
        Unsafe.WriteUnaligned(p + 4, cx);
        Unsafe.WriteUnaligned(p + 8, cy);
        Unsafe.WriteUnaligned(p + 12, radius);
        Unsafe.WriteUnaligned(p + 16, (ulong)nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawLineInline(void* canvas, float x0, float y0, float x1, float y1, in FerroSkiaInlinePaintNative pod)
    {
        byte* cur = _cur;
        if (_activeCanvas == canvas && _hasLastPod && (nuint)(_end - cur) >= 36u)
        {
            _lastOp = 0;
            Unsafe.WriteUnaligned(cur + 4, x0);
            Unsafe.WriteUnaligned(cur + 8, y0);
            Unsafe.WriteUnaligned(cur + 12, x1);
            Unsafe.WriteUnaligned(cur + 16, y1);
            if (NonColorMatchesLast(in pod))
            {
                if (pod.Color == _lastPod.Color)
                {
                    Unsafe.WriteUnaligned(cur, (uint)OpDrawLine | ((uint)FlagReuseLastPaint << 8) | (5u << 16));
                    _cur = cur + 20;
                    return;
                }
                Unsafe.WriteUnaligned(cur, (uint)OpDrawLine | ((uint)FlagColorOnly << 8) | (6u << 16));
                Unsafe.WriteUnaligned(cur + 20, pod.Color);
                _lastPod.Color = pod.Color;
                _cur = cur + 24;
                return;
            }
            Unsafe.WriteUnaligned(cur, (uint)OpDrawLine | (9u << 16));
            Unsafe.WriteUnaligned(cur + 20, pod);
            _lastPod = pod;
            _cur = cur + 36;
            return;
        }
        EnqueueDrawLineInlineSlow(canvas, x0, y0, x1, y1, in pod);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private void EnqueueDrawLineInlineSlow(void* canvas, float x0, float y0, float x1, float y1, in FerroSkiaInlinePaintNative pod)
    {
        byte* p = ReserveInline(canvas, 20, in pod, out byte flags, out uint size);
        WriteHeader(p, OpDrawLine, flags, size);
        Unsafe.WriteUnaligned(p + 4, x0);
        Unsafe.WriteUnaligned(p + 8, y0);
        Unsafe.WriteUnaligned(p + 12, x1);
        Unsafe.WriteUnaligned(p + 16, y1);
        WriteInlinePayload(p + 20, flags, in pod);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    public void EnqueueDrawLineNative(void* canvas, float x0, float y0, float x1, float y1, void* nativePaint)
    {
        byte* p = Reserve(canvas, 28);
        _hasNativeRefs = true;
        WriteHeader(p, OpDrawLine, FlagNativePaint, 28);
        Unsafe.WriteUnaligned(p + 4, x0);
        Unsafe.WriteUnaligned(p + 8, y0);
        Unsafe.WriteUnaligned(p + 12, x1);
        Unsafe.WriteUnaligned(p + 16, y1);
        Unsafe.WriteUnaligned(p + 20, (ulong)nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawArc(void* canvas, float l, float t, float r, float b, float startAngle, float sweepAngle, bool useCenter, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithPaint(canvas, 32, in pod, nativePaint, out byte flags, out uint size);
        WriteHeader(p, OpDrawArc, flags, size);
        Unsafe.WriteUnaligned(p + 4, l);
        Unsafe.WriteUnaligned(p + 8, t);
        Unsafe.WriteUnaligned(p + 12, r);
        Unsafe.WriteUnaligned(p + 16, b);
        Unsafe.WriteUnaligned(p + 20, startAngle);
        Unsafe.WriteUnaligned(p + 24, sweepAngle);
        Unsafe.WriteUnaligned(p + 28, useCenter ? 1u : 0u);
        WritePaintPayload(p + 32, flags, in pod, nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawPoints(void* canvas, uint mode, ReadOnlySpan<float> xyPairs, int pointCount, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        if (pointCount <= 0) return;
        ulong payloadBytes64 = (ulong)pointCount * 8ul;
        if (payloadBytes64 + 32ul > _cap)
        {
            EnqueueDrawPointsChunked(canvas, mode, xyPairs, pointCount, in pod, nativePaint);
            return;
        }
        uint payloadBytes = (uint)payloadBytes64;
        bool ext = payloadBytes + 28u > MaxCompactBytes;
        uint hdr = ext ? 8u : 4u;
        byte* p = ReserveWithPaint(canvas, hdr + 8u + payloadBytes, in pod, nativePaint, out byte flags, out uint size);
        if (p == null)
        {
            EnqueueDrawPointsChunked(canvas, mode, xyPairs, pointCount, in pod, nativePaint);
            return;
        }
        byte* pl = WriteVariableHeader(p, OpDrawPoints, flags, size, ext);
        Unsafe.WriteUnaligned(pl, mode);
        Unsafe.WriteUnaligned(pl + 4, (uint)pointCount);
        WritePaintPayload(pl + 8, flags, in pod, nativePaint);
        uint ptsOff = size - payloadBytes;
        fixed (float* src = xyPairs)
            Buffer.MemoryCopy(src, p + ptsOff, payloadBytes, payloadBytes);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private void EnqueueDrawPointsChunked(void* canvas, uint mode, ReadOnlySpan<float> xyPairs, int pointCount, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        int maxPts = (int)((_cap - 64u) / 8u);
        if (mode == 1) maxPts &= ~1;
        if (maxPts < 2) return;
        int idx = 0;
        while (idx < pointCount)
        {
            int take = Math.Min(maxPts, pointCount - idx);
            if (mode == 1 && (take & 1) != 0) take--;
            if (take <= 0) break;
            EnqueueDrawPoints(canvas, mode, xyPairs.Slice(idx * 2, take * 2), take, in pod, nativePaint);
            idx += (mode == 2 && idx + take < pointCount) ? (take - 1) : take;
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public bool EnqueueDrawPolyline(void* canvas, bool closed, ReadOnlySpan<float> xyPairs, int pointCount, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        if (pointCount < 2) return true;
        ulong payloadBytes64 = (ulong)pointCount * 8ul;
        if (payloadBytes64 + 32ul > _cap)
            return false;
        uint payloadBytes = (uint)payloadBytes64;
        bool ext = payloadBytes + 28u > MaxCompactBytes;
        uint hdr = ext ? 8u : 4u;
        byte* p = ReserveWithPaint(canvas, hdr + 8u + payloadBytes, in pod, nativePaint, out byte flags, out uint size);
        if (p == null) return false;
        byte* pl = WriteVariableHeader(p, OpDrawPolyline, flags, size, ext);
        Unsafe.WriteUnaligned(pl, closed ? 1u : 0u);
        Unsafe.WriteUnaligned(pl + 4, (uint)pointCount);
        WritePaintPayload(pl + 8, flags, in pod, nativePaint);
        uint ptsOff = size - payloadBytes;
        fixed (float* src = xyPairs)
            Buffer.MemoryCopy(src, p + ptsOff, payloadBytes, payloadBytes);
        return true;
    }

    /// <summary>
    /// Streams a general managed-only curved/multi-contour `SKPath` directly into `FerroSkiaRing`
    /// so Rust constructs it in a single `sk::Path::raw` call without ever heap-allocating an
    /// owned native `SKPath` handle!
    /// </summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public bool EnqueueDrawRawPath(
        void* canvas,
        int fillType,
        ReadOnlySpan<byte> verbs,
        ReadOnlySpan<float> xyPairs,
        int pointCount,
        ReadOnlySpan<float> conics,
        in FerroSkiaInlinePaintNative pod,
        void* nativePaint)
    {
        if (verbs.IsEmpty) return true;
        ulong ptsBytes64 = (ulong)pointCount * 8ul;
        ulong conicsBytes64 = (ulong)conics.Length * 4ul;
        ulong verbsPadded64 = ((ulong)verbs.Length + 3ul) & ~3ul;
        ulong dataBytes64 = ptsBytes64 + conicsBytes64 + verbsPadded64;
        if (dataBytes64 + 44ul > _cap)
            return false;
        uint dataBytes = (uint)dataBytes64;
        bool ext = dataBytes + 40u > MaxCompactBytes;
        uint hdr = ext ? 8u : 4u;
        byte* p = ReserveWithPaint(canvas, hdr + 16u + dataBytes, in pod, nativePaint, out byte flags, out uint size);
        if (p == null) return false;
        byte* pl = WriteVariableHeader(p, OpDrawRawPath, flags, size, ext);
        Unsafe.WriteUnaligned(pl, fillType);
        Unsafe.WriteUnaligned(pl + 4, (uint)verbs.Length);
        Unsafe.WriteUnaligned(pl + 8, (uint)pointCount);
        Unsafe.WriteUnaligned(pl + 12, (uint)conics.Length);
        WritePaintPayload(pl + 16, flags, in pod, nativePaint);
        byte* dst = p + (size - dataBytes);
        uint ptsBytes = (uint)ptsBytes64;
        if (ptsBytes > 0)
        {
            fixed (float* sp = xyPairs)
                Buffer.MemoryCopy(sp, dst, ptsBytes, ptsBytes);
            dst += ptsBytes;
        }
        uint conicsBytes = (uint)conicsBytes64;
        if (conicsBytes > 0)
        {
            fixed (float* cp = conics)
                Buffer.MemoryCopy(cp, dst, conicsBytes, conicsBytes);
            dst += conicsBytes;
        }
        fixed (byte* vp = verbs)
            Buffer.MemoryCopy(vp, dst, (uint)verbs.Length, (uint)verbs.Length);
        return true;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawPath(void* canvas, void* pathPtr, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithPaint(canvas, 12, in pod, nativePaint, out byte flags, out uint size);
        _hasNativeRefs = true;
        WriteHeader(p, OpDrawPath, flags, size);
        Unsafe.WriteUnaligned(p + 4, (ulong)pathPtr);
        WritePaintPayload(p + 12, flags, in pod, nativePaint);
    }

    // ---- Image, Bitmap, Surface, Picture (Inline-Paint Enabled!) -------------------------------

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawImageAt(void* canvas, void* imagePtr, float x, float y, in FerroSkiaSamplingNative sampling, bool hasPaint, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithOptionalPaint(canvas, 44, hasPaint, in pod, nativePaint, out byte flags, out uint size);
        _hasNativeRefs = true;
        WriteHeader(p, OpDrawImageAt, flags, size);
        Unsafe.WriteUnaligned(p + 4, (ulong)imagePtr);
        Unsafe.WriteUnaligned(p + 12, x);
        Unsafe.WriteUnaligned(p + 16, y);
        Unsafe.WriteUnaligned(p + 20, sampling);
        WritePaintPayload(p + 44, flags, in pod, nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawImageRect(void* canvas, void* imagePtr, bool hasSrc, float sl, float st, float sr, float sb, float dl, float dt, float dr, float db, in FerroSkiaSamplingNative sampling, bool hasPaint, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithOptionalPaint(canvas, 72, hasPaint, in pod, nativePaint, out byte flags, out uint size);
        _hasNativeRefs = true;
        WriteHeader(p, OpDrawImageRect, flags, size);
        Unsafe.WriteUnaligned(p + 4, (ulong)imagePtr);
        Unsafe.WriteUnaligned(p + 12, hasSrc ? 1u : 0u);
        Unsafe.WriteUnaligned(p + 16, sl);
        Unsafe.WriteUnaligned(p + 20, st);
        Unsafe.WriteUnaligned(p + 24, sr);
        Unsafe.WriteUnaligned(p + 28, sb);
        Unsafe.WriteUnaligned(p + 32, dl);
        Unsafe.WriteUnaligned(p + 36, dt);
        Unsafe.WriteUnaligned(p + 40, dr);
        Unsafe.WriteUnaligned(p + 44, db);
        Unsafe.WriteUnaligned(p + 48, sampling);
        WritePaintPayload(p + 72, flags, in pod, nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawBitmap(void* canvas, void* bitmapPtr, float x, float y, in FerroSkiaSamplingNative sampling, bool hasPaint, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithOptionalPaint(canvas, 44, hasPaint, in pod, nativePaint, out byte flags, out uint size);
        _hasNativeRefs = true;
        WriteHeader(p, OpDrawBitmap, flags, size);
        Unsafe.WriteUnaligned(p + 4, (ulong)bitmapPtr);
        Unsafe.WriteUnaligned(p + 12, x);
        Unsafe.WriteUnaligned(p + 16, y);
        Unsafe.WriteUnaligned(p + 20, sampling);
        WritePaintPayload(p + 44, flags, in pod, nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawBitmapRect(void* canvas, void* bitmapPtr, bool hasSrc, float sl, float st, float sr, float sb, float dl, float dt, float dr, float db, in FerroSkiaSamplingNative sampling, bool hasPaint, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithOptionalPaint(canvas, 72, hasPaint, in pod, nativePaint, out byte flags, out uint size);
        _hasNativeRefs = true;
        WriteHeader(p, OpDrawBitmapRect, flags, size);
        Unsafe.WriteUnaligned(p + 4, (ulong)bitmapPtr);
        Unsafe.WriteUnaligned(p + 12, hasSrc ? 1u : 0u);
        Unsafe.WriteUnaligned(p + 16, sl);
        Unsafe.WriteUnaligned(p + 20, st);
        Unsafe.WriteUnaligned(p + 24, sr);
        Unsafe.WriteUnaligned(p + 28, sb);
        Unsafe.WriteUnaligned(p + 32, dl);
        Unsafe.WriteUnaligned(p + 36, dt);
        Unsafe.WriteUnaligned(p + 40, dr);
        Unsafe.WriteUnaligned(p + 44, db);
        Unsafe.WriteUnaligned(p + 48, sampling);
        WritePaintPayload(p + 72, flags, in pod, nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawSurface(void* canvas, void* surfacePtr, float x, float y, in FerroSkiaSamplingNative sampling, bool hasPaint, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithOptionalPaint(canvas, 44, hasPaint, in pod, nativePaint, out byte flags, out uint size);
        _hasNativeRefs = true;
        WriteHeader(p, OpDrawSurface, flags, size);
        Unsafe.WriteUnaligned(p + 4, (ulong)surfacePtr);
        Unsafe.WriteUnaligned(p + 12, x);
        Unsafe.WriteUnaligned(p + 16, y);
        Unsafe.WriteUnaligned(p + 20, sampling);
        WritePaintPayload(p + 44, flags, in pod, nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawPicture(void* canvas, void* picPtr, bool hasMatrix, ReadOnlySpan<float> m9, bool hasPaint, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithOptionalPaint(canvas, 52, hasPaint, in pod, nativePaint, out byte flags, out uint size);
        _hasNativeRefs = true;
        WriteHeader(p, OpDrawPicture, flags, size);
        Unsafe.WriteUnaligned(p + 4, (ulong)picPtr);
        Unsafe.WriteUnaligned(p + 12, hasMatrix ? 1u : 0u);
        if (hasMatrix && m9.Length >= 9)
        {
            fixed (float* src = m9)
                Buffer.MemoryCopy(src, p + 16, 36, 36);
        }
        WritePaintPayload(p + 52, flags, in pod, nativePaint);
    }

    // ---- Text, Glyphs, Region, Vertices --------------------------------------------------------

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public bool EnqueueDrawTextUtf8(void* canvas, void* fontPtr, float x, float y, ReadOnlySpan<byte> utf8, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        if (utf8.IsEmpty) return true;
        ulong paddedBytes64 = ((ulong)utf8.Length + 3ul) & ~3ul;
        if (paddedBytes64 + 44ul > _cap)
            return false;
        uint paddedBytes = (uint)paddedBytes64;
        bool ext = paddedBytes + 40u > MaxCompactBytes;
        uint hdr = ext ? 8u : 4u;
        byte* p = ReserveWithPaint(canvas, hdr + 20u + paddedBytes, in pod, nativePaint, out byte flags, out uint size);
        if (p == null) return false;
        if (fontPtr != null) _hasNativeRefs = true;
        byte* pl = WriteVariableHeader(p, OpDrawTextUtf8, flags, size, ext);
        Unsafe.WriteUnaligned(pl, (ulong)fontPtr);
        Unsafe.WriteUnaligned(pl + 8, x);
        Unsafe.WriteUnaligned(pl + 12, y);
        Unsafe.WriteUnaligned(pl + 16, (uint)utf8.Length);
        WritePaintPayload(pl + 20, flags, in pod, nativePaint);
        uint strOff = size - paddedBytes;
        fixed (byte* src = utf8)
            Buffer.MemoryCopy(src, p + strOff, (uint)utf8.Length, (uint)utf8.Length);
        return true;
    }

    /// <summary>
    /// Encodes UTF-16 text directly into ring shared memory with a single-pass ASCII fast path
    /// (zero `GetByteCount` scan and zero intermediate allocations for typical UI labels &amp; numbers!).
    /// </summary>
    public bool EnqueueDrawText(void* canvas, void* fontPtr, float x, float y, ReadOnlySpan<char> text, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        int len = text.Length;
        if (len == 0) return true;

        // Fast single-pass ASCII check + copy for short/medium UI strings
        if (len <= 256)
        {
            uint paddedAscii = ((uint)len + 3u) & ~3u;
            bool isAscii = true;
            for (int i = 0; i < len; i++)
            {
                if (text[i] > 0x7F)
                {
                    isAscii = false;
                    break;
                }
            }
            if (isAscii)
            {
                byte* pa = ReserveWithPaint(canvas, 24u + paddedAscii, in pod, nativePaint, out byte fl, out uint sz);
                if (pa == null) return false;
                if (fontPtr != null) _hasNativeRefs = true;
                WriteHeader(pa, OpDrawTextUtf8, fl, sz);
                Unsafe.WriteUnaligned(pa + 4, (ulong)fontPtr);
                Unsafe.WriteUnaligned(pa + 12, x);
                Unsafe.WriteUnaligned(pa + 16, y);
                Unsafe.WriteUnaligned(pa + 20, (uint)len);
                WritePaintPayload(pa + 24, fl, in pod, nativePaint);
                byte* dst = pa + (sz - paddedAscii);
                for (int i = 0; i < len; i++)
                    dst[i] = (byte)text[i];
                return true;
            }
        }

        int byteLen = Encoding.UTF8.GetByteCount(text);
        if (byteLen <= 0) return true;
        ulong paddedBytes64 = ((ulong)byteLen + 3ul) & ~3ul;
        if (paddedBytes64 + 44ul > _cap)
            return false;
        uint paddedBytes = (uint)paddedBytes64;
        bool ext = paddedBytes + 40u > MaxCompactBytes;
        uint hdr = ext ? 8u : 4u;
        byte* p = ReserveWithPaint(canvas, hdr + 20u + paddedBytes, in pod, nativePaint, out byte flags, out uint size);
        if (p == null) return false;
        if (fontPtr != null) _hasNativeRefs = true;
        byte* pl = WriteVariableHeader(p, OpDrawTextUtf8, flags, size, ext);
        Unsafe.WriteUnaligned(pl, (ulong)fontPtr);
        Unsafe.WriteUnaligned(pl + 8, x);
        Unsafe.WriteUnaligned(pl + 12, y);
        Unsafe.WriteUnaligned(pl + 16, (uint)byteLen);
        WritePaintPayload(pl + 20, flags, in pod, nativePaint);
        uint strOff = size - paddedBytes;
        Encoding.UTF8.GetBytes(text, new Span<byte>(p + strOff, byteLen));
        return true;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawTextBlob(void* canvas, void* blobPtr, float x, float y, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithPaint(canvas, 20, in pod, nativePaint, out byte flags, out uint size);
        _hasNativeRefs = true;
        WriteHeader(p, OpDrawTextBlob, flags, size);
        Unsafe.WriteUnaligned(p + 4, (ulong)blobPtr);
        Unsafe.WriteUnaligned(p + 12, x);
        Unsafe.WriteUnaligned(p + 16, y);
        WritePaintPayload(p + 20, flags, in pod, nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public bool EnqueueDrawGlyphs(void* canvas, void* fontPtr, float ox, float oy, ReadOnlySpan<ushort> glyphs, ReadOnlySpan<float> posXy, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        int count = Math.Min(glyphs.Length, posXy.Length / 2);
        if (count <= 0) return true;
        ulong ptsBytes64 = (ulong)count * 8ul;
        ulong glyphBytes64 = (ulong)count * 2ul;
        ulong dataBytes64 = (ptsBytes64 + glyphBytes64 + 3ul) & ~3ul;
        if (dataBytes64 + 44ul > _cap)
            return false;
        uint dataBytes = (uint)dataBytes64;
        bool ext = dataBytes + 40u > MaxCompactBytes;
        uint hdr = ext ? 8u : 4u;
        byte* p = ReserveWithPaint(canvas, hdr + 20u + dataBytes, in pod, nativePaint, out byte flags, out uint size);
        if (p == null) return false;
        _hasNativeRefs = true;
        byte* pl = WriteVariableHeader(p, OpDrawGlyphs, flags, size, ext);
        Unsafe.WriteUnaligned(pl, (ulong)fontPtr);
        Unsafe.WriteUnaligned(pl + 8, ox);
        Unsafe.WriteUnaligned(pl + 12, oy);
        Unsafe.WriteUnaligned(pl + 16, (uint)count);
        WritePaintPayload(pl + 20, flags, in pod, nativePaint);
        byte* dst = p + (size - dataBytes);
        uint ptsBytes = (uint)ptsBytes64;
        fixed (float* pp = posXy)
            Buffer.MemoryCopy(pp, dst, ptsBytes, ptsBytes);
        fixed (ushort* gp = glyphs)
            Buffer.MemoryCopy(gp, dst + ptsBytes, (uint)glyphBytes64, (uint)glyphBytes64);
        return true;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawRegion(void* canvas, void* regionPtr, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithPaint(canvas, 12, in pod, nativePaint, out byte flags, out uint size);
        _hasNativeRefs = true;
        WriteHeader(p, OpDrawRegion, flags, size);
        Unsafe.WriteUnaligned(p + 4, (ulong)regionPtr);
        WritePaintPayload(p + 12, flags, in pod, nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawVertices(void* canvas, void* verticesPtr, uint blendMode, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithPaint(canvas, 16, in pod, nativePaint, out byte flags, out uint size);
        _hasNativeRefs = true;
        WriteHeader(p, OpDrawVertices, flags, size);
        Unsafe.WriteUnaligned(p + 4, (ulong)verticesPtr);
        Unsafe.WriteUnaligned(p + 12, blendMode);
        WritePaintPayload(p + 16, flags, in pod, nativePaint);
    }
}
