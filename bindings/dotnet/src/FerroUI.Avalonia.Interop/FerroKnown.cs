using System.Threading.Tasks;
using FerroAbi = FerroUI.Abi.FerroUI_Avalonia_Interop.FerroAbi;

namespace FerroUI.Avalonia.Interop;

/// <summary>Objects FerroUI gives back as the ones .NET has for them (<c>known</c> of <c>bind.json</c>): it knows the object of a handle weakly.</summary>
public static unsafe class FerroKnown
{
    /// <summary>What a new object owns: it is the one of its handle from now on.</summary>
    public static FerroOwned Own(ulong handle, object of)
    {
        if (handle == 0) return null!;
        nint weak = FerroImports.KnownAs(handle, 0);
        if (weak != 0) { var known = GCHandle.FromIntPtr(weak); known.Target = of; }
        else FerroImports.KnownAs(handle, GCHandle.ToIntPtr(GCHandle.Alloc(of, GCHandleType.Weak)));
        return new(handle);
    }

    /// <summary>The object of a handle, which this takes: the one that is there, or a new one of the class with the number FerroUI has for it.</summary>
    public static object? Of(ulong handle, Func<int, ulong, object?> make)
    {
        if (handle == 0) return null;
        int number;
        nint weak = FerroImports.KnownPeer(handle, &number);
        if (weak == 0 || GCHandle.FromIntPtr(weak).Target is not { } known) return make(number, handle);
        _ = FerroAbi.ferro_opaque_release(handle);
        return known;
    }

    /// <summary>The handle FerroUI has of an object of an application until it has no use for that (<c>Kept</c> in Rust), 0 for none, and the object of one.</summary>
    public static void* Keep(object? of) => of is null ? null : (void*)GCHandle.ToIntPtr(GCHandle.Alloc(of));
    public static T? Kept<T>(void* handle) where T : class => handle == null ? null : GCHandle.FromIntPtr((nint)handle).Target as T;

    /// <summary>What ends a task when FerroUI has done what it is of: a function for <c>FerroEvent.Ended</c>, which gets the status and the handle of what came of it.</summary>
    public static void* Ends<T>(TaskCompletionSource<T> task, Func<ulong, T> made)
        => (void*)GCHandle.ToIntPtr(GCHandle.Alloc((Action<int, ulong>)((status, handle) => { if (status == 0) task.TrySetResult(made(handle)); else task.TrySetException(FerroNative.Failure(status)!); })));
}
