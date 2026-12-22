using System.Numerics;

namespace FerroUI.Avalonia.Interop;

/// <summary>What FerroUI has for a dispatcher of .NET (`managed_jobs.rs`): the turns of its jobs, what runs them, and its timers. Who has the jobs is derived from it.</summary>
public abstract unsafe partial class FerroJobs
{
    /// <summary>The lowest priority of the jobs that run.</summary>
    public const int Lowest = -5;

    private readonly JobPlaces _places;
    private readonly bool _isUiThread;
    private long _since;
    private (FerroRun How, CancellationToken Until) _run;

    /// <param name="platform">0 for that of FerroUI, which has the jobs of both sides. Else it is one of .NET, that says with 2 when there is time for jobs below input.</param>
    /// <param name="before">Whose timers go on here, with the time each has left.</param>
    protected FerroJobs(int platform, FerroJobs? before)
    {
        _isUiThread = platform == 0 && FerroNative.IsUiThread;
        _places = FerroImports.JobsNew((void*)GCHandle.ToIntPtr(GCHandle.Alloc(this, GCHandleType.Weak)), (delegate* unmanaged[Cdecl]<void*, int, long, long>)Asked, platform, before is null ? null : before._places.Jobs);
    }

    ~FerroJobs() { if (FerroImports.JobsFree(_places.Jobs) is not 0 and var handle) GCHandle.FromIntPtr(handle).Free(); }

    /// <summary>Whether the loops of the dispatcher end before another job runs.</summary>
    protected abstract bool IsEnding { get; }

    /// <summary>Does what FerroUI asks for: runs a job or a tick, or asks the platform.</summary>
    protected abstract long Ask(FerroAsk what, long value);

    /// <summary>Gives a job its turn. Where the last thing FerroUI has to do is a turn of this priority, it is one more of those, which is written. Any thread.</summary>
    public void Place(int priority)
    {
        ref uint last = ref *_places.LastTurns;
        for (uint seen = Volatile.Read(ref last); (seen >> 24 & 0x7F) == (uint)(priority - _places.First + 1) && (seen & 0xFFFFFF) != 0xFFFFFF;)
        {
            uint now = Interlocked.CompareExchange(ref last, seen + 1, seen);
            if (now == seen) return;
            seen = now;
        }
        FerroNative.Check(FerroImports.JobsPost(_places.Jobs, priority));
        GC.KeepAlive(this);
    }

    /// <summary>Whether another job of the priority of this turn runs at once, which is a turn less for FerroUI: its turn is the next one there, and nothing
    /// but the last job has happened since. FerroUI looks at its timers after a millisecond at most.</summary>
    private bool GoesOn(int priority)
    {
        ref uint last = ref *_places.LastTurns;
        uint first = 1u << 31 | (uint)(priority - _places.First + 1) << 24;
        for (uint seen = Volatile.Read(ref last); seen >= first + 2 && seen <= first + 0xFFFFFF;)
        {
            if (*_places.GoesOn == 0 || _places.First + BitOperations.Log2(Volatile.Read(ref *_places.Waiting)) != priority || Ask(FerroAsk.Now, 0) != _since) return false;
            uint now = Interlocked.CompareExchange(ref last, seen - 1, seen);
            if (now == seen) return true;
            seen = now;
        }
        return false;
    }

    /// <summary>Whether the platform of FerroUI can run a loop inside its own.</summary>
    public bool HasLoops => FerroImports.JobsHasLoops(_places.Jobs);

    /// <summary>Has the platform call for the jobs that wait. Any thread.</summary>
    public void Wake() { FerroNative.Check(FerroImports.JobsWake(_places.Jobs)); GC.KeepAlive(this); }

    /// <summary>Has the timer with a number tick each time after some ticks (100 nanoseconds) from now on, or no more where they are negative. Any thread.</summary>
    protected void SetTimer(long timer, int priority, long ticks) { FerroNative.Check(FerroImports.JobsTimer(_places.Jobs, timer, priority, ticks)); GC.KeepAlive(this); }

    /// <summary>Runs the jobs of both sides down to a priority, a loop, or what the platform was asked for, until the token is canceled, and throws what a job of
    /// .NET threw. The thread of the dispatcher only.</summary>
    public void Run(FerroRun how, CancellationToken token = default, int least = Lowest)
    {
        if (token.IsCancellationRequested) return;
        // A loop hears of the end with a turn, and one around this looks for its own again.
        using var end = how == FerroRun.Loop ? token.UnsafeRegister(static jobs => ((FerroJobs)jobs!).End(), this) : default;
        if (_isUiThread) FerroCulture.Send();
        var around = _run;
        _run = (how, token);
        try { FerroCalls.JobsRun(_places.Jobs, (int)how, least); }
        finally { if ((_run = around).Until.IsCancellationRequested) End(); }
    }

    private void End() => Place(_places.Last);

    /// <summary>Runs what has its turn, and what follows it at once. 1: the others wait until who runs the jobs is back.</summary>
    private long Answer(FerroAsk what, long value)
    {
        if (what > FerroAsk.Tick) return Ask(what, value);
        _since = Ask(FerroAsk.Now, 0);
        while (true)
        {
            Ask(what, value);
            if (_isUiThread) FerroCulture.Send();
            if (_run.Until.IsCancellationRequested || _run.How > FerroRun.Loop && IsEnding) return 1;
            if (what == FerroAsk.Tick || !GoesOn((int)value)) return 0;
        }
    }
}
