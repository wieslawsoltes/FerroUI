#nullable enable
// The dispatcher of .NET on that of FerroUI. The jobs, the waits and the awaits are those of the original (links.props, originals.json); the queue, the
// wake-up, the loops, the clock and the timers are FerroUI's: each job has a turn there, by its priority.

namespace Avalonia.Threading
{
    /// <summary>The jobs of a dispatcher: for each priority those that have it, in the order in which they were queued. One that is taken back or gets another
    /// priority stays where it is, for nobody. Every member is called with the lock of the dispatcher, but <see cref="RunFirst"/>.</summary>
    internal sealed class FerroJobQueue(Dispatcher dispatcher, IDispatcherImpl platform, FerroJobQueue? before)
        : FerroJobs(platform switch { FerroDispatcherImpl => 0, IDispatcherImplWithExplicitBackgroundProcessing => 2, _ => 1 }, before)
    {
        // The runtime has the code of a queue of objects; that of a heap by numbers would be compiled at every start.
        private readonly Queue<DispatcherOperation>?[] _jobs = before?._jobs ?? new Queue<DispatcherOperation>?[DispatcherPriority.MaxValue - DispatcherPriority.Inactive + 1];
        private readonly Dictionary<long, DispatcherTimer> _timers = before?._timers ?? new();
        private long _last = before?._last ?? 0;

        public DispatcherPriority MaxPriority => Peek()?.Priority ?? DispatcherPriority.Invalid;

        public DispatcherOperation? Peek()
        {
            for (int i = _jobs.Length - 1; i >= 0; i--)
                for (var jobs = _jobs[i]; jobs != null && jobs.TryPeek(out var job); jobs.Dequeue()) if (job.IsQueued && job.Priority - DispatcherPriority.Inactive == i) return job;
            return null;
        }

        public void Enqueue(DispatcherPriority priority, DispatcherOperation job)
        {
            ref var jobs = ref _jobs[priority - DispatcherPriority.Inactive];
            if (job.Number == 0) job.Number = ++_last;
            (jobs ??= new()).Enqueue(job);
            // One that had another priority goes before those that were queued after it.
            if (job.Number != _last) jobs = new(jobs.OrderBy(static one => one.Number));
            if (priority.Value >= Lowest) Place(priority.Value);
        }

        public void ChangeItemPriority(DispatcherOperation job, DispatcherPriority priority) => Enqueue(priority, job);

        /// <summary>Hears the platform, which is new and has turns for all jobs.</summary>
        public void Hear()
        {
            if (platform is FerroDispatcherImpl own) own.Jobs = this;
            platform.Signaled += () => Hear(FerroRun.Signaled);
            platform.Timer += () => Hear(FerroRun.Timer);
            if (platform is IDispatcherImplWithExplicitBackgroundProcessing background) background.ReadyForBackgroundProcessing += () => Hear(FerroRun.Ready);
            PlaceAll();
        }

        private long PlaceAll()
        {
            for (int i = Lowest - DispatcherPriority.Inactive; i < _jobs.Length; i++)
                if (_jobs[i] is { } jobs) foreach (var job in jobs) if (job.IsQueued && job.Priority - DispatcherPriority.Inactive == i) Place(job.Priority.Value);
            return 1;
        }

        /// <summary>The dispatcher has ended, the only one that calls for it, and its timers end, those of FerroUI on the UI thread too. Another thread has no part in it.</summary>
        public void EndTimers() { if (dispatcher.CheckAccess()) Run(FerroRun.End); }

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
                _jobs[job.Priority - DispatcherPriority.Inactive]!.Dequeue();
                job.Status = DispatcherOperationStatus.Executing;
            }
            job.Execute();
            return true;
        }

        /// <summary>FerroUI hears before the next job what becomes of a timer until then. The thread of the dispatcher only.</summary>
        public void Note(DispatcherTimer timer, DispatcherPriority priority, long ticks, bool begins)
        {
            if (timer.IsKnown = ticks >= 0) _timers[timer.Number] = timer;
            else _timers.Remove(timer.Number);
            FerroTimers.Note(in _places, timer.Number, priority.Value, ticks, ticks < 0 ? 0 : platform.Now, begins);
        }

        /// <summary>The timers that run on the UI thread, for a test. One of FerroUI has an object here for as long as the test needs it.</summary>
        public List<DispatcherTimer> Timers => [.. Enumerable.Range(0, int.MaxValue).Select(FerroImports.TimerAt).TakeWhile(static timer => timer.Number != 0)
            .Select(timer => _timers.GetValueOrDefault(timer.Number) ?? new() { Number = timer.Number, Interval = new(timer.Ticks) })];

        protected override bool IsEnding => dispatcher.HasShutdownStarted;

        protected override long Ask(FerroAsk what, long value)
        {
            switch (what)
            {
                case FerroAsk.Turn: RunFirst((int)value); break;
                case FerroAsk.Tick: _timers.GetValueOrDefault(value)?.RunTick(); break;
                case FerroAsk.Signal: platform.Signal(); break;
                case FerroAsk.Timer: platform.UpdateTimer(value == long.MinValue ? null : value); break;
                case FerroAsk.Now: return platform.Now;
                case FerroAsk.Input: return platform is IDispatcherImplWithPendingInput { CanQueryPendingInput: true } input ? input.HasPendingInput ? 1 : 0 : -1;
                case FerroAsk.Ready: ((IDispatcherImplWithExplicitBackgroundProcessing)platform).RequestBackgroundProcessing(); break;
                case FerroAsk.Loop: dispatcher.MainLoop(default); break;
                case FerroAsk.End: dispatcher.InvokeShutdown(); break;
                case FerroAsk.Places: lock (dispatcher.InstanceLock) return PlaceAll();
            }
            return 0;
        }
    }

    public partial class DispatcherOperation
    {
        /// <summary>The number of the job in its dispatcher, 0 before it is queued.</summary>
        internal long Number { get; set; }
        internal bool IsQueued => Number != 0 && Status == DispatcherOperationStatus.Pending;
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
        public void UpdateTimer(long? dueTimeInMs) => Jobs.EndTimers();
        public bool CanQueryPendingInput => true;
        public bool HasPendingInput => false;
        internal FerroJobQueue Jobs = null!;
        public void RunLoop(CancellationToken token) => Jobs.Run(FerroRun.Loop, token);
    }

    public partial class Dispatcher
    {
        internal bool HasShutdownFinished => _hasShutdownFinished;
        internal FerroJobQueue _queue = null!;

#pragma warning disable CA2255 // the dispatcher has to hear of FerroUI before an application calls anything
        [ModuleInitializer]
        internal static void Listen() => FerroNative.WhenStarted(UseFerro);
#pragma warning restore CA2255

        /// <summary>Gives FerroUI, on each thread it gets, what the program has turned out to need (<see cref="Media.Fonts.FontAssets"/>).</summary>
        internal static Action? Given;

        /// <summary>FerroUI runs on this thread: the dispatcher of the thread is its, and no other thread is the UI thread.</summary>
        private static void UseFerro()
        {
            if (!FerroNative.IsUiThread) return;
            Given?.Invoke();
            // Another thread that asked first after a reset of the tests gives the place back. A dispatcher that is made now has no other platform before.
            lock (s_globalLock)
                if (s_uiThread?.CheckAccess() != true) s_uiThread = FromThread(Thread.CurrentThread) ?? new Dispatcher(new FerroDispatcherImpl());
            if (UIThread is { _initialized: false } dispatcher) dispatcher.ReplaceImplementation(new FerroDispatcherImpl());
        }

        private IControlledDispatcherImpl? _controlledImpl => _impl is FerroDispatcherImpl && !_queue.HasLoops ? null : _impl as IControlledDispatcherImpl;

        /// <summary>FerroUI has another dispatcher for this one with another platform, where each job has its turn.</summary>
        private void ReplaceImplementation(IDispatcherImpl? impl)
        {
            using var _ = NonPumpingLockHelper.Use();
            if (impl?.CurrentThreadIsLoopThread == false) throw new InvalidOperationException("IDispatcherImpl belongs to a different thread");
            _initialized |= impl != null;
            _impl = impl ?? new FerroDispatcherImpl();
            lock (InstanceLock) (_queue = new(this, _impl, _queue)).Hear();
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

        internal static List<DispatcherTimer> SnapshotTimersForUnitTests() => s_uiThread!._queue.Timers;
    }

    public partial class DispatcherTimer
    {
        private static long s_last;
        private Action? _fire;
        /// <summary>FerroUI has the timer that runs by this number, and knows it or will before the next job.</summary>
        internal long Number { get; init; } = Interlocked.Increment(ref s_last);
        internal bool IsKnown;

        /// <summary>FerroUI has the timer as it is now, unless a job has its next tick already. The thread of the dispatcher does it for any other.</summary>
        private void Arm(bool begins = false)
        {
            bool runs = _isEnabled && _operation is not { IsQueued: true } && !_dispatcher.HasShutdownFinished;
            if (!_dispatcher.CheckAccess()) _dispatcher.Post(() => Arm(begins), DispatcherPriority.Send);
            else if (runs || IsKnown) _dispatcher._queue.Note(this, _priority, runs ? _interval.Ticks : -1, begins);
        }

        /// <summary>A handler that failed was the last one the timer has called.</summary>
        internal void RunTick()
        {
            if (_dispatcher.HasShutdownFinished || _operation is not { } operation) { _dispatcher._queue.Note(this, _priority, -1, false); return; }
            operation.Status = DispatcherOperationStatus.Executing;
            operation.Execute();
        }
    }
}
