using System;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

namespace FerroUI.SkiaSharp.Interop;

/// <summary>
/// Thread-local pinned shared-memory Skia command ring encoder.
/// Writes `SKCanvas` commands directly into pinned native shared memory using
/// `Unsafe.WriteUnaligned` with ZERO P/Invoke per draw call, delta-eliding repeated
/// inline paints (`FlagReuseLastPaint`: 24 B vs 40 B per rect), encoding UTF-8 directly
/// into ring memory, and flushing onto either an owned `SKSurface` canvas or a live
/// borrowed FerroUI `ISkiaApiLease` canvas in a single C ABI call.
/// </summary>
public sealed unsafe class FerroSkiaRing
{
    public const ushort FlagNativePaint = 0x8000;
    public const ushort FlagReuseLastPaint = 0x4000;

    public const ushort OpClear = 1;
    public const ushort OpSave = 2;
    public const ushort OpSaveLayer = 3;
    public const ushort OpRestore = 4;
    public const ushort OpRestoreToCount = 5;
    public const ushort OpTranslate = 6;
    public const ushort OpScale = 7;
    public const ushort OpRotate = 8;
    public const ushort OpSkew = 9;
    public const ushort OpConcatM33 = 10;
    public const ushort OpSetMatrixM33 = 11;
    public const ushort OpResetMatrix = 12;
    public const ushort OpClipRect = 13;
    public const ushort OpClipRRect = 14;
    public const ushort OpClipPath = 15;
    public const ushort OpDrawColor = 16;
    public const ushort OpDrawRect = 17;
    public const ushort OpDrawRoundRect = 18;
    public const ushort OpDrawRRectRadii = 19;
    public const ushort OpDrawOval = 20;
    public const ushort OpDrawCircle = 21;
    public const ushort OpDrawLine = 22;
    public const ushort OpDrawArc = 23;
    public const ushort OpDrawPoints = 24;
    public const ushort OpDrawPolyline = 25;
    public const ushort OpDrawPath = 26;
    public const ushort OpDrawImageAt = 27;
    public const ushort OpDrawImageRect = 28;
    public const ushort OpDrawTextUtf8 = 29;
    public const ushort OpDrawTextBlob = 30;
    public const ushort OpDrawPicture = 31;
    public const ushort OpDrawRegion = 32;
    public const ushort OpDrawPaint = 33;
    public const ushort OpDrawBitmap = 34;
    public const ushort OpDrawBitmapRect = 35;

    [ThreadStatic]
    private static FerroSkiaRing? s_current;

    private readonly FerroSkiaRingNative* _ring;
    private byte* _buf;
    private uint _cap;
    private uint _pos;
    private void* _activeCanvas;
    private bool _hasNativeRefs;
    private FerroSkiaInlinePaintNative _lastPod;
    private bool _hasLastPod;
    private readonly System.Collections.Generic.List<object> _retained = new(64);

    private FerroSkiaRing(FerroSkiaRingNative* ring)
    {
        _ring = ring;
        _buf = ring->Buffer;
        _cap = ring->Capacity;
        _pos = 0;
        _activeCanvas = null;
        _hasNativeRefs = false;
        _hasLastPod = false;
    }

    public static FerroSkiaRing Current
    {
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        get
        {
            var r = s_current;
            if (r != null) return r;
            return InitThreadRing(256 * 1024);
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
        if (r != null && r._hasNativeRefs && r._pos != 0)
            r.FlushCore();
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static long FlushCurrentIfCanvas(void* canvas)
    {
        var r = s_current;
        if (r != null && r._pos != 0 && r._activeCanvas == canvas)
            return r.FlushCore();
        return 0;
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static FerroSkiaRing InitThreadRing(uint capacity)
    {
        var native = FerroSkiaNative.Api->RingInit(capacity);
        if (native == null || native->Buffer == null)
            throw new InvalidOperationException("Failed to initialize FerroSkiaRing.");
        var inst = new FerroSkiaRing(native);
        s_current = inst;
        return inst;
    }

    public ulong TotalFlushes => _ring != null ? *_ring->FlushCount : 0;
    public ulong TotalOps => _ring != null ? *_ring->OpCount : 0;
    public uint PendingBytes => _pos;
    public uint Capacity => _cap;

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public long Flush()
    {
        if (_pos == 0 || _activeCanvas == null)
            return 0;
        return FlushCore();
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public long FlushIfCanvas(void* canvas)
    {
        if (_pos != 0 && _activeCanvas == canvas)
            return FlushCore();
        return 0;
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private long FlushCore()
    {
        var target = _activeCanvas;
        uint bytes = _pos;
        _pos = 0;
        _hasNativeRefs = false;
        // Reset per-batch paint cache so every flush batch is 100% self-contained.
        _hasLastPod = false;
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
            // Refresh pointer & capacity after flush in case native ring grew via RingInit.
            if (_pos == 0 && _ring != null)
            {
                _buf = _ring->Buffer;
                _cap = _ring->Capacity;
            }
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private byte* Reserve(void* canvas, uint sizeAligned)
    {
        if (_activeCanvas == canvas && sizeAligned <= _cap - _pos)
        {
            byte* ptr = _buf + _pos;
            _pos += sizeAligned;
            return ptr;
        }
        return ReserveSlow(canvas, sizeAligned);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private byte* ReserveSlow(void* canvas, uint sizeAligned)
    {
        if (_activeCanvas != canvas)
        {
            if (_pos != 0 && _activeCanvas != null)
                FlushCore();
            _activeCanvas = canvas;
            _hasLastPod = false;
        }
        if (sizeAligned > _cap)
            return null;
        int retries = 0;
        while (sizeAligned > _cap - _pos)
        {
            if (retries++ >= 4)
                return null;
            if (_pos != 0)
                FlushCore();
            if (sizeAligned > _cap)
                return null;
        }
        byte* ptr = _buf + _pos;
        _pos += sizeAligned;
        return ptr;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static void WriteHeader(byte* p, ushort op, ushort flags, uint size)
    {
        Unsafe.WriteUnaligned(p, (ulong)op | ((ulong)flags << 16) | ((ulong)size << 32));
    }

    /// <summary>
    /// Computes the paint payload encoding (0 bytes reuse, 8 bytes native, or 16 bytes inline POD)
    /// BEFORE reserving ring space, shrinking consecutive same-paint draws by 16 bytes!
    /// </summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private uint SelectPaintEncoding(void* canvas, in FerroSkiaInlinePaintNative pod, void* nativePaint, out ushort flags)
    {
        if (nativePaint != null)
        {
            flags = FlagNativePaint;
            return 8u;
        }
        if (_activeCanvas == canvas && _hasLastPod && _lastPod.BitEquals(in pod))
        {
            flags = FlagReuseLastPaint;
            return 0u;
        }
        flags = 0;
        return 16u;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private byte* ReserveWithPaint(void* canvas, uint baseSize, in FerroSkiaInlinePaintNative pod, void* nativePaint, out ushort flags, out uint totalSize)
    {
        uint paintSize = SelectPaintEncoding(canvas, in pod, nativePaint, out flags);
        totalSize = baseSize + paintSize;
        if (_activeCanvas == canvas && totalSize <= _cap - _pos)
        {
            byte* ptr = _buf + _pos;
            _pos += totalSize;
            return ptr;
        }
        return ReserveWithPaintSlow(canvas, baseSize, ref flags, ref totalSize);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private byte* ReserveWithPaintSlow(void* canvas, uint baseSize, ref ushort flags, ref uint totalSize)
    {
        if (_activeCanvas != canvas)
        {
            if (_pos != 0 && _activeCanvas != null)
                FlushCore();
            _activeCanvas = canvas;
            _hasLastPod = false;
            if (flags == FlagReuseLastPaint)
            {
                flags = 0;
                totalSize = baseSize + 16u;
            }
        }
        int retries = 0;
        while (totalSize > _cap - _pos)
        {
            if (retries++ >= 4)
                return null;
            if (_pos != 0)
                FlushCore();
            // After a flush, _hasLastPod is false — re-encode inline POD cleanly!
            if (flags == FlagReuseLastPaint)
            {
                flags = 0;
                totalSize = baseSize + 16u;
            }
            if (totalSize > _cap)
                return null;
        }
        byte* ptr = _buf + _pos;
        _pos += totalSize;
        return ptr;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private void WritePaintPayload(byte* dst, ushort flags, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        if (flags == FlagReuseLastPaint)
            return;
        if (flags == FlagNativePaint)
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

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueClear(void* canvas, uint argb)
    {
        byte* p = Reserve(canvas, 16);
        WriteHeader(p, OpClear, 0, 16);
        Unsafe.WriteUnaligned(p + 8, argb);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueSave(void* canvas)
    {
        byte* p = Reserve(canvas, 8);
        WriteHeader(p, OpSave, 0, 8);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueSaveLayer(void* canvas, bool hasBounds, float l, float t, float r, float b, void* nativePaint)
    {
        byte* p = Reserve(canvas, 40);
        if (nativePaint != null) _hasNativeRefs = true;
        WriteHeader(p, OpSaveLayer, 0, 40);
        Unsafe.WriteUnaligned(p + 8, hasBounds ? 1u : 0u);
        Unsafe.WriteUnaligned(p + 12, l);
        Unsafe.WriteUnaligned(p + 16, t);
        Unsafe.WriteUnaligned(p + 20, r);
        Unsafe.WriteUnaligned(p + 24, b);
        Unsafe.WriteUnaligned(p + 28, 0u);
        Unsafe.WriteUnaligned(p + 32, (ulong)nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueRestore(void* canvas)
    {
        byte* p = Reserve(canvas, 8);
        WriteHeader(p, OpRestore, 0, 8);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueRestoreToCount(void* canvas, int count)
    {
        byte* p = Reserve(canvas, 16);
        WriteHeader(p, OpRestoreToCount, 0, 16);
        Unsafe.WriteUnaligned(p + 8, count);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueTranslate(void* canvas, float dx, float dy)
    {
        byte* p = Reserve(canvas, 16);
        WriteHeader(p, OpTranslate, 0, 16);
        Unsafe.WriteUnaligned(p + 8, dx);
        Unsafe.WriteUnaligned(p + 12, dy);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueScale(void* canvas, float sx, float sy)
    {
        byte* p = Reserve(canvas, 16);
        WriteHeader(p, OpScale, 0, 16);
        Unsafe.WriteUnaligned(p + 8, sx);
        Unsafe.WriteUnaligned(p + 12, sy);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueRotate(void* canvas, float deg, float px = 0f, float py = 0f)
    {
        byte* p = Reserve(canvas, 24);
        WriteHeader(p, OpRotate, 0, 24);
        Unsafe.WriteUnaligned(p + 8, deg);
        Unsafe.WriteUnaligned(p + 12, px);
        Unsafe.WriteUnaligned(p + 16, py);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueSkew(void* canvas, float sx, float sy)
    {
        byte* p = Reserve(canvas, 16);
        WriteHeader(p, OpSkew, 0, 16);
        Unsafe.WriteUnaligned(p + 8, sx);
        Unsafe.WriteUnaligned(p + 12, sy);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueMatrix(void* canvas, ushort op, ReadOnlySpan<float> m9)
    {
        byte* p = Reserve(canvas, 48);
        WriteHeader(p, op, 0, 48);
        fixed (float* src = m9)
            Buffer.MemoryCopy(src, p + 8, 36, 36);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueResetMatrix(void* canvas)
    {
        byte* p = Reserve(canvas, 8);
        WriteHeader(p, OpResetMatrix, 0, 8);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueClipRect(void* canvas, float l, float t, float r, float b, byte clipOp, bool antialias)
    {
        byte* p = Reserve(canvas, 32);
        WriteHeader(p, OpClipRect, 0, 32);
        Unsafe.WriteUnaligned(p + 8, l);
        Unsafe.WriteUnaligned(p + 12, t);
        Unsafe.WriteUnaligned(p + 16, r);
        Unsafe.WriteUnaligned(p + 20, b);
        p[24] = clipOp;
        p[25] = antialias ? (byte)1 : (byte)0;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueClipRRect(void* canvas, float l, float t, float r, float b, ReadOnlySpan<float> radii8, byte clipOp, bool antialias)
    {
        byte* p = Reserve(canvas, 64);
        WriteHeader(p, OpClipRRect, 0, 64);
        Unsafe.WriteUnaligned(p + 8, l);
        Unsafe.WriteUnaligned(p + 12, t);
        Unsafe.WriteUnaligned(p + 16, r);
        Unsafe.WriteUnaligned(p + 20, b);
        fixed (float* rad = radii8)
            Buffer.MemoryCopy(rad, p + 24, 32, 32);
        p[56] = clipOp;
        p[57] = antialias ? (byte)1 : (byte)0;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueClipPath(void* canvas, void* pathPtr, byte clipOp, bool antialias)
    {
        byte* p = Reserve(canvas, 24);
        _hasNativeRefs = true;
        WriteHeader(p, OpClipPath, 0, 24);
        Unsafe.WriteUnaligned(p + 8, (ulong)pathPtr);
        p[16] = clipOp;
        p[17] = antialias ? (byte)1 : (byte)0;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawColor(void* canvas, uint argb, uint blendMode)
    {
        byte* p = Reserve(canvas, 16);
        WriteHeader(p, OpDrawColor, 0, 16);
        Unsafe.WriteUnaligned(p + 8, argb);
        Unsafe.WriteUnaligned(p + 12, blendMode);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawPaint(void* canvas, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithPaint(canvas, 8, in pod, nativePaint, out ushort flags, out uint size);
        WriteHeader(p, OpDrawPaint, flags, size);
        WritePaintPayload(p + 8, flags, in pod, nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawRect(void* canvas, float l, float t, float r, float b, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithPaint(canvas, 24, in pod, nativePaint, out ushort flags, out uint size);
        WriteHeader(p, OpDrawRect, flags, size);
        Unsafe.WriteUnaligned(p + 8, l);
        Unsafe.WriteUnaligned(p + 12, t);
        Unsafe.WriteUnaligned(p + 16, r);
        Unsafe.WriteUnaligned(p + 20, b);
        WritePaintPayload(p + 24, flags, in pod, nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawRoundRect(void* canvas, float l, float t, float r, float b, float rx, float ry, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithPaint(canvas, 32, in pod, nativePaint, out ushort flags, out uint size);
        WriteHeader(p, OpDrawRoundRect, flags, size);
        Unsafe.WriteUnaligned(p + 8, l);
        Unsafe.WriteUnaligned(p + 12, t);
        Unsafe.WriteUnaligned(p + 16, r);
        Unsafe.WriteUnaligned(p + 20, b);
        Unsafe.WriteUnaligned(p + 24, rx);
        Unsafe.WriteUnaligned(p + 28, ry);
        WritePaintPayload(p + 32, flags, in pod, nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawRRectRadii(void* canvas, float l, float t, float r, float b, ReadOnlySpan<float> radii8, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithPaint(canvas, 56, in pod, nativePaint, out ushort flags, out uint size);
        WriteHeader(p, OpDrawRRectRadii, flags, size);
        Unsafe.WriteUnaligned(p + 8, l);
        Unsafe.WriteUnaligned(p + 12, t);
        Unsafe.WriteUnaligned(p + 16, r);
        Unsafe.WriteUnaligned(p + 20, b);
        fixed (float* rad = radii8)
            Buffer.MemoryCopy(rad, p + 24, 32, 32);
        WritePaintPayload(p + 56, flags, in pod, nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawOval(void* canvas, float l, float t, float r, float b, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithPaint(canvas, 24, in pod, nativePaint, out ushort flags, out uint size);
        WriteHeader(p, OpDrawOval, flags, size);
        Unsafe.WriteUnaligned(p + 8, l);
        Unsafe.WriteUnaligned(p + 12, t);
        Unsafe.WriteUnaligned(p + 16, r);
        Unsafe.WriteUnaligned(p + 20, b);
        WritePaintPayload(p + 24, flags, in pod, nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawCircle(void* canvas, float cx, float cy, float radius, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithPaint(canvas, 24, in pod, nativePaint, out ushort flags, out uint size);
        WriteHeader(p, OpDrawCircle, flags, size);
        Unsafe.WriteUnaligned(p + 8, cx);
        Unsafe.WriteUnaligned(p + 12, cy);
        Unsafe.WriteUnaligned(p + 16, radius);
        Unsafe.WriteUnaligned(p + 20, 0f);
        WritePaintPayload(p + 24, flags, in pod, nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawLine(void* canvas, float x0, float y0, float x1, float y1, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithPaint(canvas, 24, in pod, nativePaint, out ushort flags, out uint size);
        WriteHeader(p, OpDrawLine, flags, size);
        Unsafe.WriteUnaligned(p + 8, x0);
        Unsafe.WriteUnaligned(p + 12, y0);
        Unsafe.WriteUnaligned(p + 16, x1);
        Unsafe.WriteUnaligned(p + 20, y1);
        WritePaintPayload(p + 24, flags, in pod, nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawArc(void* canvas, float l, float t, float r, float b, float startAngle, float sweepAngle, bool useCenter, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithPaint(canvas, 40, in pod, nativePaint, out ushort flags, out uint size);
        WriteHeader(p, OpDrawArc, flags, size);
        Unsafe.WriteUnaligned(p + 8, l);
        Unsafe.WriteUnaligned(p + 12, t);
        Unsafe.WriteUnaligned(p + 16, r);
        Unsafe.WriteUnaligned(p + 20, b);
        Unsafe.WriteUnaligned(p + 24, startAngle);
        Unsafe.WriteUnaligned(p + 28, sweepAngle);
        Unsafe.WriteUnaligned(p + 32, useCenter ? 1u : 0u);
        Unsafe.WriteUnaligned(p + 36, 0u);
        WritePaintPayload(p + 40, flags, in pod, nativePaint);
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
        byte* p = ReserveWithPaint(canvas, 16u + payloadBytes, in pod, nativePaint, out ushort flags, out uint size);
        if (p == null)
        {
            EnqueueDrawPointsChunked(canvas, mode, xyPairs, pointCount, in pod, nativePaint);
            return;
        }
        WriteHeader(p, OpDrawPoints, flags, size);
        Unsafe.WriteUnaligned(p + 8, mode);
        Unsafe.WriteUnaligned(p + 12, (uint)pointCount);
        WritePaintPayload(p + 16, flags, in pod, nativePaint);
        uint ptsOff = size - payloadBytes;
        fixed (float* src = xyPairs)
            Buffer.MemoryCopy(src, p + ptsOff, payloadBytes, payloadBytes);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private void EnqueueDrawPointsChunked(void* canvas, uint mode, ReadOnlySpan<float> xyPairs, int pointCount, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        int maxPts = (int)((_cap - 64u) / 8u);
        if (mode == 1) maxPts &= ~1; // Lines mode requires even point counts per chunk
        if (maxPts < 2) return;
        int idx = 0;
        while (idx < pointCount)
        {
            int take = Math.Min(maxPts, pointCount - idx);
            if (mode == 1 && (take & 1) != 0) take--;
            if (take <= 0) break;
            EnqueueDrawPoints(canvas, mode, xyPairs.Slice(idx * 2, take * 2), take, in pod, nativePaint);
            // Polygon mode connects consecutive vertices, so overlap by 1 vertex across chunk boundaries.
            idx += (mode == 2 && idx + take < pointCount) ? (take - 1) : take;
        }
    }

    /// <summary>
    /// Streams a simple polyline directly into `FerroSkiaRing`. Returns `false` if the polyline
    /// exceeds ring capacity so the caller falls back to `EnqueueDrawPath(path.SyncNativeHandle())`.
    /// </summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public bool EnqueueDrawPolyline(void* canvas, bool closed, ReadOnlySpan<float> xyPairs, int pointCount, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        if (pointCount < 2) return true;
        ulong payloadBytes64 = (ulong)pointCount * 8ul;
        if (payloadBytes64 + 32ul > _cap)
            return false;
        uint payloadBytes = (uint)payloadBytes64;
        byte* p = ReserveWithPaint(canvas, 16u + payloadBytes, in pod, nativePaint, out ushort flags, out uint size);
        if (p == null) return false;
        WriteHeader(p, OpDrawPolyline, flags, size);
        Unsafe.WriteUnaligned(p + 8, closed ? 1u : 0u);
        Unsafe.WriteUnaligned(p + 12, (uint)pointCount);
        WritePaintPayload(p + 16, flags, in pod, nativePaint);
        uint ptsOff = size - payloadBytes;
        fixed (float* src = xyPairs)
            Buffer.MemoryCopy(src, p + ptsOff, payloadBytes, payloadBytes);
        return true;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawPath(void* canvas, void* pathPtr, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithPaint(canvas, 16, in pod, nativePaint, out ushort flags, out uint size);
        _hasNativeRefs = true;
        WriteHeader(p, OpDrawPath, flags, size);
        Unsafe.WriteUnaligned(p + 8, (ulong)pathPtr);
        WritePaintPayload(p + 16, flags, in pod, nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawImageAt(void* canvas, void* imagePtr, float x, float y, in FerroSkiaSamplingNative sampling, void* nativePaint)
    {
        byte* p = Reserve(canvas, 56);
        _hasNativeRefs = true;
        WriteHeader(p, OpDrawImageAt, 0, 56);
        Unsafe.WriteUnaligned(p + 8, (ulong)imagePtr);
        Unsafe.WriteUnaligned(p + 16, x);
        Unsafe.WriteUnaligned(p + 20, y);
        Unsafe.WriteUnaligned(p + 24, sampling);
        Unsafe.WriteUnaligned(p + 48, (ulong)nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawImageRect(void* canvas, void* imagePtr, bool hasSrc, float sl, float st, float sr, float sb, float dl, float dt, float dr, float db, in FerroSkiaSamplingNative sampling, void* nativePaint)
    {
        byte* p = Reserve(canvas, 88);
        _hasNativeRefs = true;
        WriteHeader(p, OpDrawImageRect, 0, 88);
        Unsafe.WriteUnaligned(p + 8, (ulong)imagePtr);
        Unsafe.WriteUnaligned(p + 16, hasSrc ? 1u : 0u);
        Unsafe.WriteUnaligned(p + 20, sl);
        Unsafe.WriteUnaligned(p + 24, st);
        Unsafe.WriteUnaligned(p + 28, sr);
        Unsafe.WriteUnaligned(p + 32, sb);
        Unsafe.WriteUnaligned(p + 36, dl);
        Unsafe.WriteUnaligned(p + 40, dt);
        Unsafe.WriteUnaligned(p + 44, dr);
        Unsafe.WriteUnaligned(p + 48, db);
        Unsafe.WriteUnaligned(p + 52, sampling);
        Unsafe.WriteUnaligned(p + 80, (ulong)nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawBitmap(void* canvas, void* bitmapPtr, float x, float y, in FerroSkiaSamplingNative sampling, void* nativePaint)
    {
        byte* p = Reserve(canvas, 56);
        _hasNativeRefs = true;
        WriteHeader(p, OpDrawBitmap, 0, 56);
        Unsafe.WriteUnaligned(p + 8, (ulong)bitmapPtr);
        Unsafe.WriteUnaligned(p + 16, x);
        Unsafe.WriteUnaligned(p + 20, y);
        Unsafe.WriteUnaligned(p + 24, sampling);
        Unsafe.WriteUnaligned(p + 48, (ulong)nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawBitmapRect(void* canvas, void* bitmapPtr, bool hasSrc, float sl, float st, float sr, float sb, float dl, float dt, float dr, float db, in FerroSkiaSamplingNative sampling, void* nativePaint)
    {
        byte* p = Reserve(canvas, 88);
        _hasNativeRefs = true;
        WriteHeader(p, OpDrawBitmapRect, 0, 88);
        Unsafe.WriteUnaligned(p + 8, (ulong)bitmapPtr);
        Unsafe.WriteUnaligned(p + 16, hasSrc ? 1u : 0u);
        Unsafe.WriteUnaligned(p + 20, sl);
        Unsafe.WriteUnaligned(p + 24, st);
        Unsafe.WriteUnaligned(p + 28, sr);
        Unsafe.WriteUnaligned(p + 32, sb);
        Unsafe.WriteUnaligned(p + 36, dl);
        Unsafe.WriteUnaligned(p + 40, dt);
        Unsafe.WriteUnaligned(p + 44, dr);
        Unsafe.WriteUnaligned(p + 48, db);
        Unsafe.WriteUnaligned(p + 52, sampling);
        Unsafe.WriteUnaligned(p + 80, (ulong)nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public bool EnqueueDrawTextUtf8(void* canvas, void* fontPtr, float x, float y, ReadOnlySpan<byte> utf8, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        if (utf8.IsEmpty) return true;
        ulong paddedBytes64 = ((ulong)utf8.Length + 7ul) & ~7ul;
        if (paddedBytes64 + 48ul > _cap)
            return false;
        uint paddedBytes = (uint)paddedBytes64;
        byte* p = ReserveWithPaint(canvas, 32u + paddedBytes, in pod, nativePaint, out ushort flags, out uint size);
        if (p == null) return false;
        if (fontPtr != null) _hasNativeRefs = true;
        WriteHeader(p, OpDrawTextUtf8, flags, size);
        Unsafe.WriteUnaligned(p + 8, (ulong)fontPtr);
        Unsafe.WriteUnaligned(p + 16, x);
        Unsafe.WriteUnaligned(p + 20, y);
        Unsafe.WriteUnaligned(p + 24, (uint)utf8.Length);
        Unsafe.WriteUnaligned(p + 28, 0u);
        WritePaintPayload(p + 32, flags, in pod, nativePaint);
        uint strOff = size - paddedBytes;
        fixed (byte* src = utf8)
            Buffer.MemoryCopy(src, p + strOff, (uint)utf8.Length, (uint)utf8.Length);
        return true;
    }

    /// <summary>
    /// Encodes UTF-16 text directly into ring shared memory with zero intermediate allocations.
    /// Returns `false` if text exceeds ring capacity so caller can draw via `SKTextBlob`.
    /// </summary>
    public bool EnqueueDrawText(void* canvas, void* fontPtr, float x, float y, ReadOnlySpan<char> text, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        if (text.IsEmpty) return true;
        int byteLen = Encoding.UTF8.GetByteCount(text);
        if (byteLen <= 0) return true;
        ulong paddedBytes64 = ((ulong)byteLen + 7ul) & ~7ul;
        if (paddedBytes64 + 48ul > _cap)
            return false;
        uint paddedBytes = (uint)paddedBytes64;
        byte* p = ReserveWithPaint(canvas, 32u + paddedBytes, in pod, nativePaint, out ushort flags, out uint size);
        if (p == null) return false;
        if (fontPtr != null) _hasNativeRefs = true;
        WriteHeader(p, OpDrawTextUtf8, flags, size);
        Unsafe.WriteUnaligned(p + 8, (ulong)fontPtr);
        Unsafe.WriteUnaligned(p + 16, x);
        Unsafe.WriteUnaligned(p + 20, y);
        Unsafe.WriteUnaligned(p + 24, (uint)byteLen);
        Unsafe.WriteUnaligned(p + 28, 0u);
        WritePaintPayload(p + 32, flags, in pod, nativePaint);
        uint strOff = size - paddedBytes;
        Encoding.UTF8.GetBytes(text, new Span<byte>(p + strOff, byteLen));
        return true;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawTextBlob(void* canvas, void* blobPtr, float x, float y, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithPaint(canvas, 24, in pod, nativePaint, out ushort flags, out uint size);
        _hasNativeRefs = true;
        WriteHeader(p, OpDrawTextBlob, flags, size);
        Unsafe.WriteUnaligned(p + 8, (ulong)blobPtr);
        Unsafe.WriteUnaligned(p + 16, x);
        Unsafe.WriteUnaligned(p + 20, y);
        WritePaintPayload(p + 24, flags, in pod, nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawPicture(void* canvas, void* picPtr, bool hasMatrix, ReadOnlySpan<float> m9, void* nativePaint)
    {
        byte* p = Reserve(canvas, 64);
        _hasNativeRefs = true;
        WriteHeader(p, OpDrawPicture, 0, 64);
        Unsafe.WriteUnaligned(p + 8, (ulong)picPtr);
        Unsafe.WriteUnaligned(p + 16, hasMatrix ? 1u : 0u);
        if (hasMatrix && m9.Length >= 9)
        {
            fixed (float* src = m9)
                Buffer.MemoryCopy(src, p + 20, 36, 36);
        }
        Unsafe.WriteUnaligned(p + 56, (ulong)nativePaint);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public void EnqueueDrawRegion(void* canvas, void* regionPtr, in FerroSkiaInlinePaintNative pod, void* nativePaint)
    {
        byte* p = ReserveWithPaint(canvas, 16, in pod, nativePaint, out ushort flags, out uint size);
        _hasNativeRefs = true;
        WriteHeader(p, OpDrawRegion, flags, size);
        Unsafe.WriteUnaligned(p + 8, (ulong)regionPtr);
        WritePaintPayload(p + 16, flags, in pod, nativePaint);
    }
}
