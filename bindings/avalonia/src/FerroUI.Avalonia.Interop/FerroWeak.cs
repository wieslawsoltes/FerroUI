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

    public static GCHandle For(object target)
    {
        nint handle;
        lock (s_unused)
            if (!s_unused.TryPop(out handle)) return GCHandle.Alloc(target, GCHandleType.WeakTrackResurrection);
        var weak = GCHandle.FromIntPtr(handle);
        weak.Target = target;
        return weak;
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
