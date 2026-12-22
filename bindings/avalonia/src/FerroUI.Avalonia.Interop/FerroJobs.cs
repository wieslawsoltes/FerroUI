using System.Runtime.ExceptionServices;

namespace FerroUI.Avalonia.Interop;

/// <summary>The dispatcher of FerroUI for that of .NET (`managed_jobs.rs`): the places of its jobs, the loops that run them, and its timer.</summary>
public static class FerroJobs
{
    /// <summary>The lowest priority of the jobs that run.</summary>
    public const int Lowest = -5;
    private const int Highest = 9;

    private static long s_loops;
    private static int s_runners;
    private static ExceptionDispatchInfo? s_failure;

    /// <summary>Runs the first job of a priority, whose turn has come.</summary>
    public static Action<int>? Turn { get; set; }

    /// <summary>The time given to <see cref="SetTimer"/> is over.</summary>
    public static Action? Timer { get; set; }

    /// <summary>Whether the platform can run a loop inside its own.</summary>
    public static bool HasLoops => FerroImports.HasLoops();

    /// <summary>Gives a job of .NET its place behind the jobs of its priority. Any thread. False: FerroUI runs none yet.</summary>
    public static bool Place(int priority) => FerroImports.PostJob(priority) == 0;

    /// <summary>The highest priority a job waits with, or one below <see cref="Lowest"/> for none. UI thread only.</summary>
    public static int Next()
    {
        FerroCulture.Send();
        // What goes with a handle may make jobs.
        return FerroHandleRegistry.IsPending ? Highest : FerroImports.NextJob();
    }

    /// <summary>Runs the jobs of both sides down to a priority, and throws what one of .NET threw. UI thread only.</summary>
    public static void Run(int least)
    {
        Begin();
        End(FerroImports.RunJobs(least));
    }

    /// <summary>Runs the loop of the platform until the token is canceled, and throws what a job of .NET threw. UI thread only.</summary>
    public static void RunLoop(CancellationToken token)
    {
        object number = ++s_loops;
        using var end = token.UnsafeRegister(static loop => FerroImports.EndJobsLoop((long)loop!), number);
        Begin();
        End(FerroImports.RunJobsLoop((long)number));
    }

    /// <summary>Has FerroUI call <see cref="Timer"/> once after a time; negative for never. UI thread only.</summary>
    public static void SetTimer(long milliseconds) => FerroNative.Check(FerroImports.JobTimer(milliseconds));

    private static void Begin()
    {
        FerroChanges.TakeIfPending();
        FerroHandleRegistry.DrainPendingReleases();
        FerroCulture.Send();
        s_runners++;
    }

    private static void End(int status)
    {
        s_runners--;
        var failure = s_failure;
        s_failure = null;
        failure?.Throw();
        FerroNative.Check(status);
    }

    internal static void RunTurn(int priority)
    {
        Turn?.Invoke(priority);
        FerroCulture.Send();
    }

    internal static void RunTimer() => Timer?.Invoke();

    /// <summary>What a job threw is thrown where the jobs are run. FerroUI runs none of the others until then.</summary>
    internal static void Failed(Exception e)
    {
        if (s_runners == 0) Console.Error.WriteLine($"FerroUI.Avalonia: a job failed: {e}");
        else s_failure ??= ExceptionDispatchInfo.Capture(e);
    }
}
