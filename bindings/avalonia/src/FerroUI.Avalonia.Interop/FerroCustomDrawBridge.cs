#nullable enable
using System;
using System.Collections.Concurrent;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace FerroUI.Avalonia.Interop;

/// <summary>
/// Thread-safe, zero-copy bridge connecting `Avalonia.Base`'s `DrawingContext.Custom`
/// and `Avalonia.Skia`'s `ISkiaSharpApiLeaseFeature` directly to FerroUI's native
/// `ICustomDrawOperation` render pass.
/// </summary>
public static unsafe class FerroCustomDrawBridge
{
    private static readonly ConcurrentDictionary<long, object> s_ops = new();
    private static readonly ConcurrentDictionary<Type, Func<nint, double, object?>> s_featureResolvers = new();
    private static long s_nextOpId;

    public static Action<object, nint, double>? RenderDispatcher { get; set; }
    public static Func<object, double, double, bool>? HitTestDispatcher { get; set; }
    public static Action<object>? DisposeDispatcher { get; set; }
    public static Action<nint>? PostRenderCleanup { get; set; }

    public static void RegisterFeatureResolver(Type featureType, Func<nint, double, object?> resolver)
    {
        s_featureResolvers[featureType] = resolver;
    }

    public static object? ResolveFeature(Type featureType, nint skCanvasPtr, double currentOpacity)
    {
        if (s_featureResolvers.TryGetValue(featureType, out var resolver))
            return resolver(skCanvasPtr, currentOpacity);
        return null;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void OnCustomDrawRender(long opId, void* skCanvasPtr, double currentOpacity)
    {
        try
        {
            if (s_ops.TryGetValue(opId, out var op) && RenderDispatcher is { } dispatch)
            {
                dispatch(op, (nint)skCanvasPtr, currentOpacity);
            }
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine($"FerroUI.Avalonia ICustomDrawOperation.Render error: {ex}");
        }
        finally
        {
            try
            {
                if (skCanvasPtr != null)
                    PostRenderCleanup?.Invoke((nint)skCanvasPtr);
            }
            catch { }
        }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static byte OnCustomDrawHitTest(long opId, double x, double y)
    {
        try
        {
            if (s_ops.TryGetValue(opId, out var op) && HitTestDispatcher is { } dispatch)
                return dispatch(op, x, y) ? (byte)1 : (byte)0;
        }
        catch { }
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void OnCustomDrawDispose(long opId)
    {
        try
        {
            if (s_ops.TryRemove(opId, out var op) && DisposeDispatcher is { } dispatch)
                dispatch(op);
        }
        catch { }
    }

    public static bool EnqueueCustomDraw(long ctxToken, double x, double y, double w, double h, object customOp)
    {
        if (ctxToken >= 0 || customOp is null || !FerroNative.IsAvailable || !FerroNative.HasV3)
            return false;

        long opId = System.Threading.Interlocked.Increment(ref s_nextOpId);
        s_ops[opId] = customOp;
        int st = FerroNative.Api->CtxDrawCustom(
            ctxToken,
            x, y, w, h,
            opId,
            (void*)(delegate* unmanaged[Cdecl]<long, void*, double, void>)&OnCustomDrawRender,
            (void*)(delegate* unmanaged[Cdecl]<long, double, double, byte>)&OnCustomDrawHitTest,
            (void*)(delegate* unmanaged[Cdecl]<long, void>)&OnCustomDrawDispose);
        if (st != FerroNative.FerroOk)
        {
            s_ops.TryRemove(opId, out _);
            return false;
        }
        return true;
    }
}

