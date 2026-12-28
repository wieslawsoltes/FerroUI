namespace FerroUI.Avalonia.Interop;

/// <summary>What FerroUI has for a dispatcher of .NET (`managed_jobs.rs`): the turns of its jobs, what runs them, and its timers. Who has the jobs is derived from it.</summary>
public abstract unsafe partial class FerroJobs
{
    /// <summary>The lowest priority of the jobs that run.</summary>
    public const int Lowest = -5;

    protected readonly JobPlaces _places;
    private readonly bool _isUiThread;
    private (FerroRun How, CancellationToken Until) _run;

    /// <param name="platform">0 for that of FerroUI, which has the jobs of both sides. Else it is one of .NET, that says with 2 when there is time for jobs below input.</param>
    /// <param name="before">Whose timers go on here, with the time each has left.</param>
    protected FerroJobs(int platform, FerroJobs? before)
    {
        _isUiThread = platform == 0 && FerroNative.IsUiThread;
        _places = FerroImports.JobsNew((void*)GCHandle.ToIntPtr(GCHandle.Alloc(this, GCHandleType.Weak)), (delegate* unmanaged[Cdecl]<void*, int, long, long>)Asked, platform, before is null ? null : before._places.Jobs);
    }

    ~FerroJobs() { if (FerroImports.JobsFree(_places.Jobs) is not 0 and var handle) GCHandle.FromIntPtr(handle).Free(); }

    /// <summary>What the clock of FerroUI's platform shows, the time of the timers. The thread of the dispatcher only.</summary>
    public long Now => FerroImports.JobsNow(_places.Jobs);

    /// <summary>Whether the loops of the dispatcher end before another job runs.</summary>
    protected abstract bool IsEnding { get; }

    /// <summary>Does what FerroUI asks for: runs a job or a tick, or asks the platform.</summary>
    protected abstract long Ask(FerroAsk what, long value);

    /// <summary>Gives a job its turn. Any thread.</summary>
    public void Place(int priority) { FerroTurns.Add(in _places, priority); GC.KeepAlive(this); }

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
        while (true)
        {
            Ask(what, value);
            if (_isUiThread) FerroCulture.Send();
            if (_run.Until.IsCancellationRequested || _run.How > FerroRun.Loop && IsEnding) return 1;
            if (what == FerroAsk.Tick || (value = FerroTurns.Next(in _places, (int)value)) < Lowest) return 0;
        }
    }
}
