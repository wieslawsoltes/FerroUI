using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.InteropServices;
using FerroUI.Avalonia.Interop;

namespace FerroUI.Avalonia.Benchmarks;

/// <summary>The counts of the library between .NET and FerroUI (<c>tools/counting</c>), where it is the one that was loaded.</summary>
internal static unsafe class Counting
{
    private static readonly string[] s_names = [];
    private static readonly ulong* s_counts;
    private static readonly delegate* unmanaged[Cdecl]<ulong*, ulong*, void> s_heap;

    static Counting()
    {
        if (FerroNative.LoadedLibraryPath is not { } path || !NativeLibrary.TryLoad(path, out var library) || !NativeLibrary.TryGetExport(library, "ferroui_counting_names", out var names)) return;
        int count;
        byte** first = ((delegate* unmanaged[Cdecl]<int*, byte**>)names)(&count);
        s_names = new string[count];
        for (int i = 0; i < count; i++) s_names[i] = Marshal.PtrToStringUTF8((nint)first[i])!;
        s_counts = ((delegate* unmanaged[Cdecl]<ulong*>)NativeLibrary.GetExport(library, "ferroui_counting_counts"))();
        s_heap = (delegate* unmanaged[Cdecl]<ulong*, ulong*, void>)NativeLibrary.GetExport(library, "ferroui_counting_heap");
    }

    public static bool IsOn => s_names.Length != 0;

    public static ulong[] Now() => new ReadOnlySpan<ulong>(s_counts, s_names.Length).ToArray();

    public static (ulong Blocks, ulong Bytes) Heap()
    {
        ulong blocks, bytes;
        s_heap(&blocks, &bytes);
        return (blocks, bytes);
    }

    /// <summary>What was called since <paramref name="before"/>: the calls of FerroUI, those of .NET, and each function with its number.</summary>
    public static (long Calls, long Callbacks, List<(string Name, long Count)> Functions) Since(ulong[] before)
    {
        var now = Now();
        var functions = Enumerable.Range(0, now.Length).Select(i => (Name: s_names[i], Count: (long)(now[i] - before[i]))).Where(static f => f.Count != 0)
            .GroupBy(static f => f.Name).Select(static g => (Name: g.Key, Count: g.Sum(static f => f.Count))).OrderByDescending(static f => f.Count).ToList();
        return (functions.Where(static f => f.Name[0] != '<').Sum(static f => f.Count), functions.Where(static f => f.Name[0] == '<').Sum(static f => f.Count), functions);
    }
}

/// <summary>What .NET and FerroUI share and has not been given back (<c>alive.rs</c>), and what waits to be.</summary>
internal static unsafe partial class Alive
{
    private static readonly string[] s_names = ["handles", "records", "sources", "subscriptions", "templates", "lists of items", "scrolling controls", "formatted texts"];

    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_alive")] private static partial int Count(long* numbers, int capacity);

    static Alive() => NativeLibrary.SetDllImportResolver(typeof(Alive).Assembly, static (name, _, _) => name == FerroNative.LibraryName && FerroNative.LoadedLibraryPath is { } path ? NativeLibrary.Load(path) : 0);

    public static long[] Now()
    {
        var numbers = new long[s_names.Length];
        fixed (long* first = numbers)
            if (Count(first, numbers.Length) != numbers.Length) throw new InvalidOperationException("The library counts other things.");
        // Those that are made in advance are nobody's yet.
        numbers[0] -= FerroClasses.Ready;
        numbers[1] -= FerroClasses.Ready;
        return numbers;
    }

    /// <summary>Gives back what nobody has: collections, finalizers and the jobs they leave for the thread of the interface.</summary>
    public static void Settle()
    {
        for (int i = 0; i < 4; i++)
        {
            global::Avalonia.Threading.Dispatcher.UIThread.RunJobs();
            GC.Collect();
            GC.WaitForPendingFinalizers();
            FerroHandleRegistry.DrainPendingReleases();
        }
        global::Avalonia.Threading.Dispatcher.UIThread.RunJobs();
    }

    /// <summary>What there is more than before, or nothing.</summary>
    public static string More(long[] before, long[] now)
        => string.Join(", ", Enumerable.Range(0, now.Length).Where(i => now[i] > before[i]).Select(i => $"{now[i] - before[i]:+0} {s_names[i]}"));
}
