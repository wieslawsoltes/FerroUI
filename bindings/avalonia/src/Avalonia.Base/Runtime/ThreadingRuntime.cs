#nullable enable
// The dispatcher of .NET on that of FerroUI. The objects, the queue, the waits and the awaits are those of the original (links.props,
// originals.json); the order, the loops and the clock are FerroUI's: each job has a place among FerroUI's own, by its priority.

namespace Avalonia.Threading
{
    public partial class DispatcherOperation
    {
        /// <summary>The place it has among the jobs of its priority in FerroUI; 0 for none yet.</summary>
        internal ulong Place;
    }

    /// <summary>The jobs of a dispatcher, which have their places in FerroUI on its thread. A place stays when its job is taken back: its turn
    /// is nobody's then. Every member is called with the lock of the dispatcher.</summary>
    internal sealed class FerroJobQueue : DispatcherPriorityQueue
    {
        private readonly (ulong Given, ulong Turns, PriorityChain? Jobs)[] _places = new (ulong, ulong, PriorityChain?)[DispatcherPriority.MaxValue - FerroJobs.Lowest + 1];

        /// <summary>The turns of FerroUI, on its thread.</summary>
        public FerroTurns? Turns { get; set; }

        public new void Enqueue(DispatcherPriority priority, DispatcherOperation job)
        {
            base.Enqueue(priority, job);
            Place(job);
        }

        /// <summary>A job keeps its place among the others by the time it came.</summary>
        public new void ChangeItemPriority(DispatcherOperation job, DispatcherPriority priority)
        {
            base.ChangeItemPriority(job, priority);
            Place(job);
        }

        /// <summary>The turns of FerroUI are in no chain.</summary>
        public new void RemoveItem(DispatcherOperation job) { if (job.Chain != null) base.RemoveItem(job); }

        /// <summary>What runs next: the turns of FerroUI while it has jobs, its own and those with a place there.</summary>
        public new DispatcherOperation? Peek() => Turns?.Next() ?? base.Peek();

        private void Place(DispatcherOperation job)
        {
            job.Place = 0;
            int priority = job.Priority.Value;
            if (Turns is null || priority < FerroJobs.Lowest || !FerroJobs.Place(priority)) return;
            ref var places = ref _places[priority - FerroJobs.Lowest];
            places.Jobs = job.Chain;
            ulong last = ++places.Given;
            // Those behind it move on by one.
            for (; job.PriorityNext is { } next; job = next) job.Place = next.Place;
            job.Place = last;
        }

        /// <summary>Gives the jobs from before FerroUI ran any their places, the last one first.</summary>
        public void PlaceAll()
        {
            var jobs = PeekAll();
            for (int i = jobs.Count - 1; i >= 0; i--) if (jobs[i].Place == 0) Place(jobs[i]);
        }

        /// <summary>The job whose turn has come: the first of its priority. Null: it was taken back.</summary>
        public DispatcherOperation? Take(int priority)
        {
            ref var places = ref _places[priority - FerroJobs.Lowest];
            ulong turn = ++places.Turns;
            return places.Jobs is { Head: { } job } jobs && jobs.Priority.Value == priority && job.Place <= turn ? job : null;
        }
    }

    /// <summary>The jobs of FerroUI of the highest priority that waits, as one job of .NET: for who runs the jobs of the dispatcher.</summary>
    internal sealed class FerroTurns(Dispatcher dispatcher) : DispatcherOperation(dispatcher, DispatcherPriority.Inactive, true, false)
    {
        public FerroTurns? Next()
        {
            if (Dispatcher.HasShutdownStarted || !FerroNative.IsUiThread || FerroJobs.Next() is not (>= FerroJobs.Lowest and var priority)) return null;
            Priority = priority;
            Status = DispatcherOperationStatus.Pending;
            return this;
        }

        protected override void InvokeCore()
        {
            Status = DispatcherOperationStatus.Completed;
            FerroJobs.Run(Priority.Value);
        }
    }

    /// <summary>The platform of the dispatcher: FerroUI wakes the thread, and keeps the time.</summary>
    internal class FerroDispatcherImpl : IDispatcherImplWithPendingInput
    {
        public bool CurrentThreadIsLoopThread => FerroNative.IsUiThread;
        public long Now => Environment.TickCount64;

        // A job has its place in FerroUI already, which puts input first.
        public void Signal() { }
        public event Action? Signaled { add { } remove { } }
        public bool CanQueryPendingInput => true;
        public bool HasPendingInput => false;

        public event Action? Timer { add => FerroJobs.Timer += value; remove => FerroJobs.Timer -= value; }
        public void UpdateTimer(long? dueTimeInMs) => FerroJobs.SetTimer(dueTimeInMs is { } due ? Math.Max(0, due - Now) : -1);
    }

    internal sealed class FerroLoopDispatcherImpl : FerroDispatcherImpl, IControlledDispatcherImpl
    {
        public void RunLoop(CancellationToken token) => FerroJobs.RunLoop(token);
    }

    public partial class Dispatcher
    {
        private readonly FerroJobQueue _queue = new();

#pragma warning disable CA2255 // the dispatcher has to hear of FerroUI before an application calls anything
        [ModuleInitializer]
        internal static void Listen() => FerroNative.WhenStarted(UseFerro);
#pragma warning restore CA2255

        /// <summary>FerroUI runs on this thread: the dispatcher of the thread is its, and no other thread is the UI thread.</summary>
        private static void UseFerro()
        {
            if (!FerroNative.IsUiThread) return;
            Media.Fonts.FontAssets.Start();
            // Another thread that asked first after a reset of the tests gives the place back.
            lock (s_globalLock)
                if (s_uiThread is { } other && !other.CheckAccess()) s_uiThread = CurrentDispatcher;
            var dispatcher = UIThread;
            if (!dispatcher.CheckAccess() || dispatcher._initialized && dispatcher._impl is not FerroDispatcherImpl) return;
            if (dispatcher._queue.Turns is null)
            {
                dispatcher._queue.Turns = new FerroTurns(dispatcher);
                FerroJobs.Turn = dispatcher.RunTurn;
            }
            bool hasLoops = FerroJobs.HasLoops;
            if (dispatcher._impl is not FerroDispatcherImpl || hasLoops != dispatcher.SupportsRunLoops)
                dispatcher.ReplaceImplementation(hasLoops ? new FerroLoopDispatcherImpl() : new FerroDispatcherImpl());
            lock (dispatcher.InstanceLock) dispatcher._queue.PlaceAll();
        }

        private void RunTurn(int priority)
        {
            DispatcherOperation? job;
            lock (InstanceLock) job = _queue.Take(priority);
            if (job != null) ExecuteJob(job);
        }
    }
}
