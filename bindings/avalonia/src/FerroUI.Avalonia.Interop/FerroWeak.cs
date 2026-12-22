using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;

namespace FerroUI.Avalonia.Interop;

/// <summary>The weak handles FerroUI knows objects of .NET by. They are never given back to the runtime, which promises nothing for one that
/// was freed: they wait here for the next object. So a number FerroUI still has stands for nothing, or for another object, whose serials
/// are other ones (<see cref="FerroHeld"/>). It saves making a handle for each element, too.
/// They stand for their object until its memory is gone, also while finalizers run: one of them may bring the object back.</summary>
public static class FerroWeak
{
    private static readonly Stack<nint> s_unused = new();
    private static int s_made;

    /// <summary>How many objects have one, about: another thread may take one or give one back meanwhile.</summary>
    internal static int InUse => s_made - s_unused.Count;

    public static GCHandle For(object target)
    {
        nint handle;
        lock (s_unused)
            if (!s_unused.TryPop(out handle))
            {
                s_made++;
                return GCHandle.Alloc(target, GCHandleType.WeakTrackResurrection);
            }
        var weak = GCHandle.FromIntPtr(handle);
        weak.Target = target;
        return weak;
    }

    /// <summary>Handles for objects that come later: they stand for nothing yet.</summary>
    internal static void Take(Span<nint> handles)
    {
        lock (s_unused)
            foreach (ref var handle in handles)
                if (!s_unused.TryPop(out handle))
                {
                    s_made++;
                    handle = GCHandle.ToIntPtr(GCHandle.Alloc(null, GCHandleType.WeakTrackResurrection));
                }
    }

    /// <summary>The object of a handle is gone.</summary>
    public static void Release(nint handle)
    {
        if (handle == 0) return;
        Forget(handle);
        lock (s_unused) s_unused.Push(handle);
    }

    /// <summary>As <see cref="Release"/>, for a handle FerroUI may still ask for: it stands for nothing from now on.</summary>
    public static void Forget(nint handle)
    {
        var weak = GCHandle.FromIntPtr(handle);
        weak.Target = null;
    }
}

/// <summary>Owns what FerroUI keeps for an object of .NET. It is an object of its own because a finalizer keeps everything its object refers to for one
/// more collection, and because a finalizer that ran before may know the object and give it to somebody: what is owned stays as long as it is there.</summary>
public abstract class FerroOwner
{
    /// <summary>The weak handle of the object it is owned for.</summary>
    public nint Weak;

    /// <summary>Gives it back, on the thread of the finalizers.</summary>
    protected abstract void Release();

    ~FerroOwner()
    {
        if (Weak != 0 && GCHandle.FromIntPtr(Weak).Target is not null) GC.ReRegisterForFinalize(this);
        else Release();
    }
}
