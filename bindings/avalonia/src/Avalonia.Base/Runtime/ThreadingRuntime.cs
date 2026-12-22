#nullable enable
// The dispatcher of .NET on that of FerroUI. The jobs, the waits and the awaits are those of the original (links.props, originals.json); the queue, the
// wake-up, the loops, the clock and the timers are FerroUI's: each job has a turn there, by its priority.

namespace Avalonia.Threading
{
    /// <summary>The jobs of a dispatcher, by their priority and in the order in which they were queued. One that is taken back or gets another priority stays
    /// where it is, for nobody. Every member is called with the lock of the dispatcher, but <see cref="RunFirst"/>.</summary>
    internal sealed class FerroJobQueue(Dispatcher dispatcher, IDispatcherImpl platform, FerroJobQueue? before)
        : FerroJobs(platform switch { FerroDispatcherImpl => 0, IDispatcherImplWithExplicitBackgroundProcessing => 2, _ => 1 })
    {
        private readonly PriorityQueue<DispatcherOperation, long> _jobs = before?._jobs ?? new();
        private long _last = before?._last ?? 0;

        public DispatcherPriority MaxPriority => Peek()?.Priority ?? DispatcherPriority.Invalid;

        public DispatcherOperation? Peek()
        {
            for (; _jobs.TryPeek(out var job, out long place); _jobs.Dequeue()) if (job.IsQueued && place == job.Place) return job;
            return null;
        }

        public void Enqueue(DispatcherPriority priority, DispatcherOperation job)
        {
            if (job.Number == 0) job.Number = ++_last;
            _jobs.Enqueue(job, job.Place);
            if (priority.Value >= Lowest) Place(priority.Value);
        }

        public void ChangeItemPriority(DispatcherOperation job, DispatcherPriority priority) => Enqueue(priority, job);

        /// <summary>Hears the platform, which is new and has turns for all jobs.</summary>
        public void Hear()
        {
            platform.Signaled += () => Hear(FerroRun.Signaled);
            platform.Timer += () => Hear(FerroRun.Timer);
            if (platform is IDispatcherImplWithExplicitBackgroundProcessing background) background.ReadyForBackgroundProcessing += () => Hear(FerroRun.Ready);
            foreach (var (job, place) in _jobs.UnorderedItems) if (job.IsQueued && place == job.Place && job.Priority.Value >= Lowest) Place(job.Priority.Value);
        }

        private void Hear(FerroRun how) { if (dispatcher._queue == this) Run(how); }

        /// <summary>Runs the first job, unless its priority is lower than one.</summary>
        public bool RunFirst(int least)
        {
            DispatcherOperation? job;
            lock (dispatcher.InstanceLock)
            {
                if ((job = Peek()) is null || job.Priority.Value < least) return false;
                // Another thread has queued it since FerroUI chose this turn, which is that of a job that still waits.
                if (job.Priority.Value > least && dispatcher.CheckAccess()) Place(least);
                _jobs.Dequeue();
                job.Status = DispatcherOperationStatus.Executing;
            }
            job.Execute();
            return true;
        }

        protected override bool IsEnding => dispatcher.HasShutdownStarted;

        protected override long Ask(FerroAsk what, long value)
        {
            switch (what)
            {
                case FerroAsk.Turn: RunFirst((int)value); break;
                case FerroAsk.Tick: dispatcher.RunTick((nint)value); break;
                case FerroAsk.Signal: platform.Signal(); break;
                case FerroAsk.Timer: platform.UpdateTimer(value == long.MinValue ? null : value); break;
                case FerroAsk.Now: return platform.Now;
                case FerroAsk.Input: return platform is IDispatcherImplWithPendingInput { CanQueryPendingInput: true } input ? input.HasPendingInput ? 1 : 0 : -1;
                case FerroAsk.Ready: ((IDispatcherImplWithExplicitBackgroundProcessing)platform).RequestBackgroundProcessing(); break;
            }
            return 0;
        }
    }

    public partial class DispatcherOperation
    {
        /// <summary>The number of the job in its dispatcher, 0 before it is queued.</summary>
        internal long Number { get; set; }
        internal bool IsQueued => Number != 0 && Status == DispatcherOperationStatus.Pending;
        /// <summary>The highest priority is first, and of one priority the job that was queued first.</summary>
        internal long Place => (long)-_priority.Value << 56 | Number;
    }

    /// <summary>The platform FerroUI has for a thread, which wakes it and keeps the time without .NET: that of the system for the UI thread, and one that waits
    /// in its loops for any other.</summary>
    internal sealed class FerroDispatcherImpl : IControlledDispatcherImpl
    {
        public bool CurrentThreadIsLoopThread => true;
        public long Now => Environment.TickCount64;
        public void Signal() { }
        public event Action? Signaled { add { } remove { } }
        public event Action? Timer { add { } remove { } }
        public void UpdateTimer(long? dueTimeInMs) { }
        public bool CanQueryPendingInput => true;
        public bool HasPendingInput => false;
        public void RunLoop(CancellationToken token) => Dispatcher.CurrentDispatcher._queue.Run(FerroRun.Loop, token);
    }

    public partial class Dispatcher
    {
        private readonly Dictionary<nint, DispatcherTimer> _timers = [];
        internal FerroJobQueue _queue = null!;
        /// <summary>The time goes on where another platform has another clock.</summary>
        private long _clockOffset;
        internal long Now => _impl.Now + _clockOffset;

#pragma warning disable CA2255 // the dispatcher has to hear of FerroUI before an application calls anything
        [ModuleInitializer]
        internal static void Listen() => FerroNative.WhenStarted(UseFerro);
#pragma warning restore CA2255

        /// <summary>FerroUI runs on this thread: the dispatcher of the thread is its, and no other thread is the UI thread.</summary>
        private static void UseFerro()
        {
            if (!FerroNative.IsUiThread) return;
            Media.Fonts.FontAssets.Start();
            // Another thread that asked first after a reset of the tests gives the place back. A dispatcher that is made now has no other platform before.
            lock (s_globalLock)
                if (s_uiThread?.CheckAccess() != true) s_uiThread = FromThread(Thread.CurrentThread) ?? new Dispatcher(new FerroDispatcherImpl());
            if (UIThread is { _initialized: false } dispatcher) dispatcher.ReplaceImplementation(new FerroDispatcherImpl());
        }

        private IControlledDispatcherImpl? _controlledImpl => _impl is FerroDispatcherImpl && !_queue.HasLoops ? null : _impl as IControlledDispatcherImpl;

        /// <summary>FerroUI has another dispatcher for this one with another platform: each job has its turn there, and each timer its time.</summary>
        private void ReplaceImplementation(IDispatcherImpl? impl)
        {
            using var _ = NonPumpingLockHelper.Use();
            if (impl?.CurrentThreadIsLoopThread == false) throw new InvalidOperationException("IDispatcherImpl belongs to a different thread");
            long? now = _impl is null ? null : Now;
            DispatcherTimer[] timers = [.. _timers.Values];
            foreach (var timer in timers) timer.Arm(false);
            _initialized |= impl != null;
            _impl = impl ?? new FerroDispatcherImpl();
            _clockOffset = now - _impl.Now ?? 0;
            lock (InstanceLock) (_queue = new(this, _impl, _queue)).Hear();
            foreach (var timer in timers) timer.Arm();
        }

        internal bool RequestProcessing() { _queue.Wake(); return true; }

        /// <summary>On another thread the jobs run there, without those of FerroUI, as they do with the original.</summary>
        internal void RunJobs(DispatcherPriority? priority, CancellationToken cancellationToken)
        {
            if (DisabledProcessingCount > 0) throw new InvalidOperationException("Cannot perform this operation while dispatcher processing is suspended.");
            int least = Math.Max(FerroJobs.Lowest, priority?.Value ?? FerroJobs.Lowest);
            if (CheckAccess()) _queue.Run(FerroRun.Jobs, cancellationToken, least);
            else while (!cancellationToken.IsCancellationRequested && _queue.RunFirst(least)) { }
        }

        internal static void ResetForUnitTests()
        {
            if (s_uiThread is not { } dispatcher) return;
            using var end = new CancellationTokenSource(5000);
            dispatcher.DisabledProcessingCount = 0;
            dispatcher.RunJobs(null, end.Token);
            if (end.IsCancellationRequested) throw new InvalidProgramException("You've caused dispatcher loop");
            dispatcher.ShutdownImpl();
            ResetGlobalState();
        }

        internal void SetTimer(DispatcherTimer timer, ref nint known, DispatcherPriority priority, long ticks)
        {
            _timers.Remove(known);
            if ((known = _queue.SetTimer(known, priority.Value, _hasShutdownFinished ? -1 : ticks)) != 0) _timers[known] = timer;
        }

        internal void RunTick(nint timer) { if (_timers.Remove(timer, out var of) && !_hasShutdownFinished) of.RunTick(); }

        internal static List<DispatcherTimer> SnapshotTimersForUnitTests() => [.. s_uiThread!._timers.Values];
    }

    public partial class DispatcherTimer
    {
        /// <summary>That of FerroUI while one waits. The thread of the dispatcher only.</summary>
        private nint _timer;

        private void Restart()
        {
            lock (_instanceLock)
            {
                // One that was started again by a handler of the tick waits already.
                if (_operation != null) return;
                _operation = new(_dispatcher, _priority, FireTick, false);
                DueTimeInMs = _dispatcher.Now + (long)_interval.TotalMilliseconds;
            }
            Arm();
        }

        /// <summary>Has a timer of FerroUI wait for the next tick, where there is to be one. Any thread.</summary>
        internal void Arm() => Arm(true);
        internal void Arm(bool waits)
        {
            if (!_dispatcher.CheckAccess()) _dispatcher.Post(Arm, DispatcherPriority.Send);
            else lock (_instanceLock)
                _dispatcher.SetTimer(this, ref _timer, _priority, !waits || _operation is null ? -1 : _interval == TimeSpan.Zero ? 0 : Math.Max(1, (DueTimeInMs - _dispatcher.Now) * TimeSpan.TicksPerMillisecond));
        }

        /// <summary>The time has come. One that was stopped since has nothing to do.</summary>
        internal void RunTick()
        {
            _timer = 0;
            if (_operation is not { Status: DispatcherOperationStatus.Pending } operation) return;
            operation.Status = DispatcherOperationStatus.Executing;
            operation.Execute();
        }
    }
}
