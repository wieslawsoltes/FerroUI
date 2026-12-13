using System;
using System.Collections.Concurrent;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;

namespace FerroUI.Avalonia.Interop;

/// <summary>
/// Callback contract implemented by managed Avalonia controls that override
/// MeasureOverride, ArrangeOverride, Render, Pointer, or Key methods on FerroUI.
/// </summary>
public interface IFerroForeignCallbacks
{
    (double Width, double Height)? OnNativeMeasure(double availableWidth, double availableHeight) => null;
    (double Width, double Height)? OnNativeArrange(double finalWidth, double finalHeight) => null;
    void OnNativeRender(long drawContext) { }
    bool OnNativePointer(int kind, double x, double y, long modifiers) => false;
    bool OnNativeKey(int kind, long key, long modifiers) => false;
}

public enum FerroForeignBase : int
{
    Control = 1,
    Panel = 2,
    Decorator = 3,
    ContentControl = 4,
}

/// <summary>
/// Single set of `[UnmanagedCallersOnly]` static trampolines registering custom C#
/// control types with FerroUI's native `ferro_class_register` mechanism.
/// Uses weak GCHandles to prevent managed<->native GC reference cycles.
/// </summary>
public static unsafe class FerroForeignClassBridge
{
    private static readonly ConcurrentDictionary<Type, long> s_registeredTypes = new();

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void ReleaseData(void* data)
    {
        try
        {
            if (data != null)
            {
                var h = GCHandle.FromIntPtr((IntPtr)data);
                if (h.IsAllocated) h.Free();
            }
        }
        catch { }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int OnMeasure(void* data, ulong obj, double availW, double availH, double* outW, double* outH)
    {
        try
        {
            if (data != null && GCHandle.FromIntPtr((IntPtr)data).Target is IFerroForeignCallbacks cb)
            {
                var res = cb.OnNativeMeasure(availW, availH);
                if (res.HasValue)
                {
                    *outW = res.Value.Width;
                    *outH = res.Value.Height;
                    return 0;
                }
            }
        }
        catch { }
        return -1;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int OnArrange(void* data, ulong obj, double finalW, double finalH, double* outW, double* outH)
    {
        try
        {
            if (data != null && GCHandle.FromIntPtr((IntPtr)data).Target is IFerroForeignCallbacks cb)
            {
                var res = cb.OnNativeArrange(finalW, finalH);
                if (res.HasValue)
                {
                    *outW = res.Value.Width;
                    *outH = res.Value.Height;
                    return 0;
                }
            }
        }
        catch { }
        return -1;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int OnRender(void* data, ulong obj, long ctx)
    {
        try
        {
            if (data != null && GCHandle.FromIntPtr((IntPtr)data).Target is IFerroForeignCallbacks cb)
            {
                cb.OnNativeRender(ctx);
                return 0;
            }
        }
        catch { }
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int OnPointer(void* data, ulong obj, int kind, double x, double y, long modifiers)
    {
        try
        {
            if (data != null && GCHandle.FromIntPtr((IntPtr)data).Target is IFerroForeignCallbacks cb)
            {
                return cb.OnNativePointer(kind, x, y, modifiers) ? 1 : 0;
            }
        }
        catch { }
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int OnKey(void* data, ulong obj, int kind, long key, long modifiers)
    {
        try
        {
            if (data != null && GCHandle.FromIntPtr((IntPtr)data).Target is IFerroForeignCallbacks cb)
            {
                return cb.OnNativeKey(kind, key, modifiers) ? 1 : 0;
            }
        }
        catch { }
        return 0;
    }

    public static long GetOrRegisterType(
        Type clrType,
        FerroForeignBase baseKind,
        bool hasMeasure,
        bool hasArrange,
        bool hasRender,
        bool hasPointer,
        bool hasKey)
    {
        if (!FerroNative.IsAvailable) return 0;
        return s_registeredTypes.GetOrAdd(clrType, t =>
        {
            FerroNative.EnsureUiInitialized();
            var rawName = t.FullName ?? t.Name;
            var name = rawName.Replace('.', '_').Replace('+', '_').Replace('`', '_');
            var utf8 = Encoding.UTF8.GetBytes(name);
            long typeId;
            fixed (byte* ptr = utf8)
            {
                typeId = FerroNative.Api->ClassRegister(ptr, utf8.Length, (int)baseKind);
            }
            if (typeId <= 0) return 0;
            if (hasMeasure)
                FerroNative.Api->ClassOnMeasure(typeId, (void*)(delegate* unmanaged[Cdecl]<void*, ulong, double, double, double*, double*, int>)&OnMeasure);
            if (hasArrange)
                FerroNative.Api->ClassOnArrange(typeId, (void*)(delegate* unmanaged[Cdecl]<void*, ulong, double, double, double*, double*, int>)&OnArrange);
            if (hasRender)
                FerroNative.Api->ClassOnRender(typeId, (void*)(delegate* unmanaged[Cdecl]<void*, ulong, long, int>)&OnRender);
            if (hasPointer)
                FerroNative.Api->ClassOnPointer(typeId, (void*)(delegate* unmanaged[Cdecl]<void*, ulong, int, double, double, long, int>)&OnPointer);
            if (hasKey)
                FerroNative.Api->ClassOnKey(typeId, (void*)(delegate* unmanaged[Cdecl]<void*, ulong, int, long, long, int>)&OnKey);
            return typeId;
        });
    }

    public static void AttachInstance(ulong handle, IFerroForeignCallbacks instance)
    {
        if (handle == 0 || !FerroNative.IsAvailable) return;
        // Weak GCHandle breaks the managed Control <-> native FerroHandle reference cycle!
        var gch = GCHandle.Alloc(instance, GCHandleType.Weak);
        int st = FerroNative.Api->ObjectSetData(
            handle,
            (void*)GCHandle.ToIntPtr(gch),
            (void*)(delegate* unmanaged[Cdecl]<void*, void>)&ReleaseData);
        if (st != FerroNative.FerroOk)
            gch.Free();
    }

    /// <summary>
    /// Creates a v3 native custom-renderable control host (`AvaloniaCustomControl` /
    /// `Panel` / `Decorator` / `ContentControl`) that supports both standard DrawingContext
    /// primitives AND live `DrawingContext.Custom(ICustomDrawOperation)` with FerroUI's
    /// Skia `ISkiaApiLeaseFeature`.
    /// </summary>
    public static ulong CreateCustomHost(
        FerroForeignBase baseKind,
        IFerroForeignCallbacks instance,
        bool hasMeasure,
        bool hasArrange,
        bool hasRender)
    {
        if (!FerroNative.IsAvailable || !FerroNative.HasV3) return 0;
        FerroNative.EnsureUiInitialized();
        var gch = GCHandle.Alloc(instance, GCHandleType.Weak);
        void* data = (void*)GCHandle.ToIntPtr(gch);
        void* rel = (void*)(delegate* unmanaged[Cdecl]<void*, void>)&ReleaseData;
        void* meas = hasMeasure ? (void*)(delegate* unmanaged[Cdecl]<void*, ulong, double, double, double*, double*, int>)&OnMeasure : null;
        void* arr = hasArrange ? (void*)(delegate* unmanaged[Cdecl]<void*, ulong, double, double, double*, double*, int>)&OnArrange : null;
        void* ren = hasRender ? (void*)(delegate* unmanaged[Cdecl]<void*, ulong, long, int>)&OnRender : null;
        var h = FerroNative.Api->CustomCreate((int)baseKind, data, rel, meas, arr, ren);
        if (h == 0) gch.Free();
        return h;
    }
}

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

