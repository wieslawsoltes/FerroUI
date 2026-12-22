namespace FerroUI.Avalonia.Interop;

/// <summary>The weak handles FerroUI knows objects of .NET by. FerroUI keeps those nobody has any more for the next objects (<c>managed_released.rs</c>).
/// They stand for their object until its memory is gone, also while finalizers run: one of them may bring the object back.</summary>
public static unsafe class FerroWeak
{
    public static GCHandle For(object? target)
    {
        var unused = (nint)FerroImports.UnusedWeak();
        if (unused == 0) return GCHandle.Alloc(target, GCHandleType.WeakTrackResurrection);
        var weak = GCHandle.FromIntPtr(unused);
        weak.Target = target;
        return weak;
    }
}

/// <summary>Gives handles back from any thread: finalizers run on another than the one of FerroUI.</summary>
public static class FerroHandleRegistry
{
    /// <summary>Releases a handle on its thread. <paramref name="peer"/> is the weak handle FerroUI knows the object of .NET by: another object
    /// gets it once FerroUI has forgotten this one.</summary>
    public static void ScheduleRelease(ulong handle, nint peer = 0) => FerroImports.ReleaseLater(handle, peer);
    public static void DrainPendingReleases() => FerroImports.ReleaseNow();
}
