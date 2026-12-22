namespace FerroUI.Avalonia.Interop;

/// <summary>What owns the handle of a value of FerroUI, as a font family or a cursor.</summary>
public interface IFerroOwned
{
    ulong FerroHandle { get; }
}

/// <summary>What FerroUI has as an object of the property system, though it is none in .NET: a brush, a pen or an effect that does not change (<c>twins</c> in <c>bind.json</c>). Each
/// interface makes its own, so a program compiled ahead has those of the kinds it has.</summary>
public interface IFerroTwin
{
    object Twin();
}

/// <summary>What FerroUI has the same of by its words, as an easing.</summary>
public interface IFerroWords
{
    string Words { get; }
}

/// <summary>An event FerroUI raises: it is asked for it when somebody listens for the first time, and knows the object weakly. Its kinds are rows of <c>entries</c>
/// in <c>bridge.json</c>.</summary>
public sealed unsafe partial class FerroEvent
{
    private readonly object _owner;
    /// <summary>The subscription, which ends with the object.</summary>
    private readonly FerroOwned _subscription;

    /// <param name="subscribe">The function of the event: the object, the handler, its data, what frees them, and the subscription.</param>
    private FerroEvent(object owner, ulong handle, delegate*<ulong, void*, void*, void*, ulong*, int> subscribe, void* raised)
    {
        ulong subscription;
        _owner = owner;
        FerroNative.Check(subscribe(handle, raised, (void*)GCHandle.ToIntPtr(GCHandle.Alloc(this, GCHandleType.Weak)), (delegate* unmanaged[Cdecl]<void*, void>)&OnReleased, &subscription));
        _subscription = new(subscription);
    }

    private static void Release(void* data) => GCHandle.FromIntPtr((nint)data).Free();
}
