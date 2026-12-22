using System.Runtime;

namespace FerroUI.Avalonia.Interop;

/// <summary>What an application makes before its first window is there stays: a collection meanwhile looks at all of it and finds nothing.
/// So the collector waits until the window has been drawn, for as much memory as a large window takes.</summary>
public static class FerroStart
{
    private const long Most = 220_000_000, Enough = 4_000_000_000;
    private static Timer? s_latest;
    private static int s_isHeld;

    internal static void Hold()
    {
        if (s_latest is not null || OperatingSystem.IsBrowser() || GCSettings.LatencyMode == GCLatencyMode.NoGCRegion || GC.GetGCMemoryInfo().TotalAvailableMemoryBytes < Enough) return;
        // One that shows no window does not wait for it.
        s_latest = new Timer(static _ => LetGo(), null, 5_000, Timeout.Infinite);
        // The runtime may have less room for it than that.
        try { if (GC.TryStartNoGCRegion(Most)) s_isHeld = 1; }
        catch (ArgumentOutOfRangeException) { }
    }

    /// <summary>The first window is shown: its second frame comes after the first was drawn.</summary>
    public static void Shown(ulong window)
    {
        if (s_isHeld != 0) FerroNative.RequestAnimationFrame(window, _ => FerroNative.RequestAnimationFrame(window, static _ => LetGo()));
    }

    private static void LetGo()
    {
        // It ended by itself when more was needed, or the application asked for a collection. The timer is over with it: a program at rest is not woken.
        if (s_latest!.Change(Timeout.Infinite, Timeout.Infinite) && Interlocked.Exchange(ref s_isHeld, 0) != 0 && GCSettings.LatencyMode == GCLatencyMode.NoGCRegion) GC.EndNoGCRegion();
    }
}
