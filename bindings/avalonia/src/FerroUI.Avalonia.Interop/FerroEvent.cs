using System;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace FerroUI.Avalonia.Interop;

/// <summary>What owns the handle of a value of FerroUI, as a font family or a cursor.</summary>
public interface IFerroOwned
{
    ulong FerroHandle { get; }
}

/// <summary>An event FerroUI raises: it is asked for it when somebody listens for the first time, and knows the object weakly.</summary>
public sealed unsafe class FerroEvent
{
    private readonly object _owner;
    /// <summary>The subscription, which ends with the object.</summary>
    private readonly FerroOwned _subscription;

    public event EventHandler? Raised;

    /// <param name="subscribe">The function of the event: the object, the handler, its data, what frees them, and the subscription.</param>
    private FerroEvent(object owner, ulong handle, delegate*<ulong, void*, void*, void*, ulong*, int> subscribe)
    {
        ulong subscription;
        _owner = owner;
        FerroNative.Check(subscribe(handle, (delegate* unmanaged[Cdecl]<nint, void>)&OnRaised, (void*)GCHandle.ToIntPtr(GCHandle.Alloc(this, GCHandleType.Weak)), (delegate* unmanaged[Cdecl]<nint, void>)&OnReleased, &subscription));
        _subscription = new(subscription);
    }

    public static FerroEvent Of(ref FerroEvent? held, object owner, ulong handle, delegate*<ulong, void*, void*, void*, ulong*, int> subscribe) => held ??= new(owner, handle, subscribe);

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void OnRaised(nint data)
    {
        try { if (GCHandle.FromIntPtr(data).Target is FerroEvent known) known.Raised?.Invoke(known._owner, EventArgs.Empty); }
        catch (Exception e) { FerroElementBridge.Failed(e); }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void OnReleased(nint data) => GCHandle.FromIntPtr(data).Free();
}
