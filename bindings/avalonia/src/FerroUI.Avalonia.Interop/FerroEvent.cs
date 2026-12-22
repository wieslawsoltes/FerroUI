namespace FerroUI.Avalonia.Interop;

/// <summary>What owns the handle of a value of FerroUI, as a font family or a cursor.</summary>
public interface IFerroOwned
{
    ulong FerroHandle { get; }
}

/// <summary>What FerroUI has the same of by its words, as an easing.</summary>
public interface IFerroWords
{
    string Words { get; }
}

/// <summary>An event FerroUI raises: it is asked for it when somebody listens for the first time, and knows the object weakly.</summary>
public sealed unsafe partial class FerroEvent
{
    private readonly object _owner;
    /// <summary>The subscription, which ends with the object.</summary>
    private readonly FerroOwned _subscription;

    public event EventHandler? Raised;
    /// <summary>The same for an event of the other type of handlers.</summary>
    public event EventHandler<EventArgs>? RaisedWith;
    public bool IsHeard => Raised != null || RaisedWith != null;

    /// <param name="subscribe">The function of the event: the object, the handler, its data, what frees them, and the subscription.</param>
    private FerroEvent(object owner, ulong handle, delegate*<ulong, void*, void*, void*, ulong*, int> subscribe)
    {
        ulong subscription;
        _owner = owner;
        FerroNative.Check(subscribe(handle, (delegate* unmanaged[Cdecl]<void*, void>)&OnRaised, (void*)GCHandle.ToIntPtr(GCHandle.Alloc(this, GCHandleType.Weak)), (delegate* unmanaged[Cdecl]<void*, void>)&OnReleased, &subscription));
        _subscription = new(subscription);
    }

    public static FerroEvent Of(ref FerroEvent? held, object owner, ulong handle, delegate*<ulong, void*, void*, void*, ulong*, int> subscribe) => held ??= new(owner, handle, subscribe);

    private void Raise()
    {
        Raised?.Invoke(_owner, EventArgs.Empty);
        RaisedWith?.Invoke(_owner, EventArgs.Empty);
    }

    private static void Release(void* data) => GCHandle.FromIntPtr((nint)data).Free();
}
