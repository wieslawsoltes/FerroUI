using System.Numerics;
using System.Runtime.ExceptionServices;

namespace FerroUI.Avalonia.Interop;

/// <summary>The dispatcher of FerroUI for that of .NET (`managed_jobs.rs`): the places of its jobs, the loops that run them, and its timer.</summary>
public static partial class FerroJobs
{
    /// <summary>The lowest priority of the jobs that run.</summary>
    public const int Lowest = -5;

    private static long s_loops;
    private static int s_runners;
    private static ExceptionDispatchInfo? s_failure;

    /// <summary>Runs the first job of a priority, whose turn has come.</summary>
    public static Action<int>? Turn { get; set; }

    /// <summary>The time given to <see cref="SetTimer"/> is over.</summary>
    public static Action? Timer { get; set; }

    /// <summary>What waits for the thread of the interface.</summary>
    private static class Places { internal static readonly JobPlaces All = FerroImports.JobPlaces(); }

    /// <summary>The highest priority a job waits with, or one below <see cref="Lowest"/> for none: it is read. UI thread only.</summary>
    public static unsafe int Next()
    {
        FerroCulture.Send();
        ref readonly var places = ref Places.All;
        return Volatile.Read(ref *(byte*)places.HasReleased) != 0 ? places.Last : places.First + BitOperations.Log2(Volatile.Read(ref *places.Waiting));
    }

    /// <summary>Gives a job its turn among those of FerroUI. Where the last thing FerroUI has to do is a turn of this priority, it is one more of those, which
    /// is written. Any thread.</summary>
    public static unsafe void Place(int priority)
    {
        ref readonly var places = ref Places.All;
        ref uint last = ref *places.LastTurns;
        for (uint seen = Volatile.Read(ref last); seen >> 24 == (uint)(priority - places.First + 1) && (seen & 0xFFFFFF) != 0xFFFFFF;)
        {
            uint now = Interlocked.CompareExchange(ref last, seen + 1, seen);
            if (now == seen) return;
            seen = now;
        }
        FerroImports.PostJob(priority);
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

    private static void Begin()
    {
        FerroChanges.TakeIfPending();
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

    /// <summary>What a job threw is thrown where the jobs are run. FerroUI runs none of the others until then.</summary>
    internal static void Failed(Exception e)
    {
        if (s_runners == 0) Console.Error.WriteLine($"FerroUI.Avalonia: a job failed: {e}");
        else s_failure ??= ExceptionDispatchInfo.Capture(e);
    }
}
