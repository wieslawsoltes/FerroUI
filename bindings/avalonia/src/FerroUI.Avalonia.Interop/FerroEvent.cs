using System.ComponentModel;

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
    /// <summary>That of an object that says which of its properties changed.</summary>
    public event PropertyChangedEventHandler? Named;
    /// <summary>That of a collection that says where it changed, how many went there and how many came. At -1 the whole collection is another one.</summary>
    public event Action<int, int, int>? Placed;
    public bool IsHeard => Raised != null || RaisedWith != null || Named != null;

    /// <param name="subscribe">The function of the event: the object, the handler, its data, what frees them, and the subscription.</param>
    private FerroEvent(object owner, ulong handle, delegate*<ulong, void*, void*, void*, ulong*, int> subscribe, void* raised)
    {
        ulong subscription;
        _owner = owner;
        FerroNative.Check(subscribe(handle, raised, (void*)GCHandle.ToIntPtr(GCHandle.Alloc(this, GCHandleType.Weak)), (delegate* unmanaged[Cdecl]<void*, void>)&OnReleased, &subscription));
        _subscription = new(subscription);
    }

    public static FerroEvent Of(ref FerroEvent? held, object owner, ulong handle, delegate*<ulong, void*, void*, void*, ulong*, int> subscribe) => held ??= new(owner, handle, subscribe, (delegate* unmanaged[Cdecl]<void*, void>)&OnRaised);
    public static FerroEvent OfNames(ref FerroEvent? held, object owner, ulong handle, delegate*<ulong, void*, void*, void*, ulong*, int> subscribe) => held ??= new(owner, handle, subscribe, (delegate* unmanaged[Cdecl]<void*, byte*, long, void>)&OnNamed);
    public static FerroEvent OfPlaces(ref FerroEvent? held, object owner, ulong handle, delegate*<ulong, void*, void*, void*, ulong*, int> subscribe) => held ??= new(owner, handle, subscribe, (delegate* unmanaged[Cdecl]<void*, int, int, int, void>)&OnPlaced);

    private void Raise()
    {
        Raised?.Invoke(_owner, EventArgs.Empty);
        RaisedWith?.Invoke(_owner, EventArgs.Empty);
    }

    private void Raise(ReadOnlySpan<byte> name) => Raise(Encoding.UTF8.GetString(name));
    public void Raise(string name) => Named?.Invoke(_owner, new(name));
    private void Raise(int at, int removed, int added) => Placed?.Invoke(at, removed, added);

    private static void Release(void* data) => GCHandle.FromIntPtr((nint)data).Free();
}
