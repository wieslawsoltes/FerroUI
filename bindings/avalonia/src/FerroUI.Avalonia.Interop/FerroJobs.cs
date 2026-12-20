using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using System.Runtime.ExceptionServices;
using System.Runtime.InteropServices;
using System.Threading;

using FerroAbi = FerroUI.Abi.FerroUI_Avalonia_Interop.FerroAbi;

namespace FerroUI.Avalonia.Interop;

/// <summary>The dispatcher of FerroUI for that of .NET: the places of its jobs, the loops that run them, and its timer.</summary>
public static unsafe class FerroJobs
{
    /// <summary>The priorities of the jobs that run, from the lowest.</summary>
    public const int Lowest = -5, Highest = 9;

    private static readonly ulong[] s_priorities = new ulong[Highest - Lowest + 1];
    private static readonly List<int> s_skipped = new();
    private static readonly List<(ulong Frame, CancellationToken End)> s_loops = new();
    private static ulong s_dispatcher, s_loop;
    private static long s_timer;
    private static int s_runners;
    private static ExceptionDispatchInfo? s_failure;

    /// <summary>Runs the first job of a priority, whose turn has come.</summary>
    public static Action<int>? Turn { get; set; }

    /// <summary>The time given to <see cref="SetTimer"/> is over.</summary>
    public static Action? Timer { get; set; }

    private static ulong Dispatcher
    {
        get
        {
            if (s_dispatcher != 0) return s_dispatcher;
            ulong handle;
            for (int i = 0; i < s_priorities.Length; i++)
            {
                FerroAbi.Check(FerroAbi.ferro_dispatcher_priority_from_value(Lowest + i, &handle));
                s_priorities[i] = handle;
            }
            FerroAbi.Check(FerroAbi.ferro_dispatcher_ui_thread(&handle));
            return s_dispatcher = handle;
        }
    }

    /// <summary>Whether the platform can run a loop inside its own.</summary>
    public static bool HasLoops
    {
        get
        {
            byte has;
            FerroAbi.Check(FerroAbi.ferro_dispatcher_supports_run_loops(Dispatcher, &has));
            return has != 0;
        }
    }

    /// <summary>Gives a job of .NET its place behind the jobs of its priority. Any thread. False: FerroUI runs none yet.</summary>
    public static bool Place(int priority) => FerroImports.PostJob(priority, &OnTurn) == 0;

    private static bool HasJobs(int priority)
    {
        byte has;
        FerroAbi.Check(FerroAbi.ferro_dispatcher_has_jobs_with_priority(Dispatcher, s_priorities[priority - Lowest], &has));
        return has != 0;
    }

    /// <summary>The highest priority a job waits with, or one below <see cref="Lowest"/> for none. UI thread only.</summary>
    public static int Next()
    {
        FerroCulture.Send();
        // What FerroUI has not heard of yet may make jobs.
        if (FerroSharedRing.IsPending || FerroHandleRegistry.IsPending) return Highest;
        if (!HasJobs(Lowest)) return Lowest - 1;
        int low = Lowest, high = Highest;
        while (low < high)
        {
            int middle = (low + high + 1) >> 1;
            if (HasJobs(middle)) low = middle;
            else high = middle - 1;
        }
        return low;
    }

    /// <summary>Runs the jobs of both sides down to a priority, and throws what one of .NET threw. UI thread only.</summary>
    public static void Run(int least)
    {
        Prepare();
        ulong outer = s_loop;
        s_loop = 0;
        s_runners++;
        try { FerroAbi.Check(FerroAbi.ferro_dispatcher_run_jobs(Dispatcher, s_priorities[least - Lowest])); }
        finally
        {
            s_runners--;
            s_loop = outer;
        }
        ThrowFailure();
    }

    /// <summary>Runs the loop of the platform until the token is canceled, and throws what a job of .NET threw. UI thread only.</summary>
    public static void RunLoop(CancellationToken token)
    {
        Prepare();
        ulong frame, outer = s_loop;
        FerroAbi.Check(FerroAbi.ferro_dispatcher_frame_with_exit_when_requested(0, &frame));
        s_loop = frame;
        s_runners++;
        s_loops.Add((frame, token));
        try
        {
            // The token is canceled on any thread, and the loop ends on this one.
            using (token.UnsafeRegister(static _ => FerroImports.PostJob(Highest, &EndLoops), null))
                FerroAbi.Check(FerroAbi.ferro_dispatcher_push_frame(Dispatcher, frame));
        }
        finally
        {
            s_loops.RemoveAt(s_loops.Count - 1);
            s_runners--;
            s_loop = outer;
            FerroAbi.Check(FerroAbi.ferro_opaque_release(frame));
        }
        ThrowFailure();
    }

    /// <summary>Has FerroUI call <see cref="Timer"/> once after a time; negative for never. UI thread only.</summary>
    public static void SetTimer(long milliseconds)
    {
        if (s_timer != 0) FerroImports.TimerStop(s_timer);
        s_timer = milliseconds < 0 ? 0 : FerroImports.TimerStart(Math.Max(1, milliseconds), &OnTimer, 0);
        if (s_timer < 0) FerroNative.Check((int)s_timer);
    }

    private static void Prepare()
    {
        FerroSharedRing.FlushIfPending();
        FerroHandleRegistry.DrainPendingReleases();
        FerroCulture.Send();
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void OnTurn(int priority)
    {
        // Nothing runs after a job that failed until who runs the jobs has heard of it.
        if (s_failure is not null) { s_skipped.Add(priority); return; }
        try
        {
            Turn?.Invoke(priority);
            FerroCulture.Send();
        }
        catch (Exception e) { Fail(e); }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void EndLoops(int priority)
    {
        foreach (var (frame, end) in s_loops) if (end.IsCancellationRequested) FerroAbi.ferro_dispatcher_frame_set_continue(frame, 0);
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static long OnTimer(long token, long elapsed)
    {
        // It is over with this tick.
        s_timer = 0;
        try { Timer?.Invoke(); }
        catch (Exception e) { Fail(e); }
        return 1;
    }

    private static void Fail(Exception e)
    {
        if (s_runners == 0) { Console.Error.WriteLine($"FerroUI.Avalonia: a job failed: {e}"); return; }
        s_failure ??= ExceptionDispatchInfo.Capture(e);
        if (s_loop != 0) FerroAbi.ferro_dispatcher_frame_set_continue(s_loop, 0);
    }

    private static void ThrowFailure()
    {
        if (s_failure is not { } failure) return;
        s_failure = null;
        foreach (int priority in s_skipped) Place(priority);
        s_skipped.Clear();
        failure.Throw();
    }
}
