using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Rendering.Composition;
using Avalonia.Themes.Fluent;

/// <summary>What the applications whose published size is measured have in common: the Fluent theme and one window.</summary>
internal sealed class App : Application
{
    public override void Initialize()
    {
        Phases.Reached("the platform is there");
        var theme = new FluentTheme();
        Phases.Reached("the theme is made");
        Styles.Add(theme);
        Phases.Reached("the application has it");
    }

    public override void OnFrameworkInitializationCompleted()
    {
        Phases.Reached("the application is set up");
        if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop) desktop.MainWindow = new MainWindow();
        Phases.Reached("the window is made");
        base.OnFrameworkInitializationCompleted();
    }

    /// <summary>For a check without anybody at the screen: a file for when the first frame of the open window was drawn, and what the window showed a second and a half
    /// later, when it closes. Without a frame in ten seconds the application ends with an error. A console would be a part of the program that an application with
    /// windows does not have.</summary>
    public static void CloseAfter(Window window, Func<string> shown)
    {
        if (Environment.GetEnvironmentVariable("SAMPLE_SHOWN") is not { Length: > 0 } file) return;
        window.Opened += async (_, _) =>
        {
            Phases.Reached("the window is open");
            var frame = ElementComposition.GetElementVisual(window)!.Compositor.RequestCompositionBatchCommitAsync().Rendered;
            await Task.WhenAny(frame, Task.Delay(TimeSpan.FromSeconds(10)));
            if (!frame.IsCompletedSuccessfully) Environment.Exit(3);
            long drawn = (DateTime.UtcNow - DateTime.UnixEpoch).Ticks / 10;
            Phases.Reached("a frame is drawn");
            await Task.Delay(TimeSpan.FromSeconds(1.5));
            File.WriteAllText(file, $"shown {window.Bounds.Width:0}x{window.Bounds.Height:0}, {shown()}\n{drawn}");
            Phases.Write(file + ".phases");
            window.Close();
        };
    }
}

internal static class Program
{
    [STAThread]
    public static int Main(string[] args)
    {
        Phases.Reached("the program begins");
        return AppBuilder.Configure<App>().UsePlatformDetect().StartWithClassicDesktopLifetime(args);
    }
}

/// <summary>What the process has done when the start reaches a point: the instructions of all threads and of this one, from the counters of macOS. In a build with
/// <c>-p:Phases=true</c> alone, so that the published size has nothing of it.</summary>
internal static unsafe partial class Phases
{
    private static readonly List<string> s_lines = [];

    [Conditional("PHASES")]
    public static void Reached(string name)
    {
        ulong* usage = stackalloc ulong[64], counts = stackalloc ulong[32];
        ulong thread;
        // The 32nd number of a usage of the fourth kind are the instructions of the process; the counts of a thread are of the slow and of the fast cores.
        _ = proc_pid_rusage(Environment.ProcessId, 4, usage) + pthread_threadid_np(0, &thread) + proc_pidinfo(Environment.ProcessId, 34, thread, counts, 256);
        ulong own = 0;
        for (int core = 0; core < (ushort)counts[0]; core++) own += counts[1 + 5 * core];
        s_lines.Add($"{name}\t{usage[31]}\t{own}\t{Stopwatch.GetTimestamp()}");
    }

    [Conditional("PHASES")]
    public static void Write(string file) => File.WriteAllLines(file, s_lines);

    [LibraryImport("/usr/lib/libproc.dylib")] private static partial int proc_pid_rusage(int pid, int kind, ulong* usage);
    [LibraryImport("/usr/lib/libproc.dylib")] private static partial int proc_pidinfo(int pid, int kind, ulong of, void* buffer, int size);
    [LibraryImport("/usr/lib/libSystem.dylib")] private static partial int pthread_threadid_np(nint thread, ulong* id);
}
