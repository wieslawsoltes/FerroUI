#nullable enable
// The dispatcher of .NET on that of FerroUI. The objects, the queue, the waits and the awaits are those of the original (links.props,
// originals.json); the order, the loops and the clock are FerroUI's: each job has a turn among FerroUI's own, by its priority.

namespace Avalonia.Threading
{
    /// <summary>The jobs of a dispatcher, for each of which FerroUI has a turn of its priority. A turn is that of the first job of the priority, and one stays
    /// when its job is taken back or gets another priority: it is nobody's when no job is left. Every member is called with the lock of the dispatcher.</summary>
    internal sealed class FerroJobQueue : DispatcherPriorityQueue
    {
        /// <summary>The turns of FerroUI, on its thread.</summary>
        public FerroTurns? Turns { get; set; }

        public new void Enqueue(DispatcherPriority priority, DispatcherOperation job)
        {
            base.Enqueue(priority, job);
            Place(job);
        }

        public new void ChangeItemPriority(DispatcherOperation job, DispatcherPriority priority)
        {
            base.ChangeItemPriority(job, priority);
            Place(job);
        }

        /// <summary>The turns of FerroUI are in no chain.</summary>
        public new void RemoveItem(DispatcherOperation job) { if (job.Chain != null) base.RemoveItem(job); }

        /// <summary>What runs next: the turns of FerroUI while it has jobs, its own and those with a turn there.</summary>
        public new DispatcherOperation? Peek() => Turns?.Next() ?? base.Peek();

        /// <summary>The first job of a priority. Null: those there were have been taken back.</summary>
        public DispatcherOperation? First(int priority) => _priorityChains.TryGetValue(priority, out var chain) ? chain.Head : null;

        public void Place(DispatcherOperation job) { if (Turns != null && job.Priority.Value >= FerroJobs.Lowest) FerroJobs.Place(job.Priority.Value); }
    }

    /// <summary>The jobs of FerroUI of the highest priority that waits, as one job of .NET: for who runs the jobs of the dispatcher.</summary>
    internal sealed class FerroTurns(Dispatcher dispatcher) : DispatcherOperation(dispatcher, DispatcherPriority.Inactive, true, false)
    {
        /// <summary>The lowest priority of the jobs that run with it: that of this one, or a lower one that is asked for.</summary>
        public int Least { get; set; }

        public FerroTurns? Next()
        {
            if (Dispatcher.HasShutdownStarted || !FerroNative.IsUiThread || FerroJobs.Next() is not (>= FerroJobs.Lowest and var priority)) return null;
            Priority = Least = priority;
            Status = DispatcherOperationStatus.Pending;
            return this;
        }

        protected override void InvokeCore()
        {
            Status = DispatcherOperationStatus.Completed;
            FerroJobs.Run(Least);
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
            // Another thread that asked first after a reset of the tests gives the place back. A dispatcher that is made now has no other platform before.
            lock (s_globalLock)
                if (s_uiThread?.CheckAccess() != true) s_uiThread = FromThread(Thread.CurrentThread) ?? new Dispatcher(Platform());
            var dispatcher = UIThread;
            if (!dispatcher.CheckAccess() || dispatcher._initialized && dispatcher._impl is not FerroDispatcherImpl) return;
            if (dispatcher._queue.Turns is null)
            {
                dispatcher._queue.Turns = new FerroTurns(dispatcher);
                FerroJobs.Turn = dispatcher.RunTurn;
            }
            if (dispatcher._impl is not FerroDispatcherImpl || FerroJobs.HasLoops != dispatcher.SupportsRunLoops) dispatcher.ReplaceImplementation(Platform());
            // The jobs from before FerroUI ran any.
            lock (dispatcher.InstanceLock) dispatcher._queue.PeekAll().ForEach(dispatcher._queue.Place);
        }

        private static FerroDispatcherImpl Platform() => FerroJobs.HasLoops ? new FerroLoopDispatcherImpl() : new FerroDispatcherImpl();

        private void RunTurn(int priority)
        {
            do
            {
                DispatcherOperation? job;
                lock (InstanceLock) job = _queue.First(priority);
                if (job != null) ExecuteJob(job);
            }
            while (FerroJobs.GoesOn(priority));
        }
    }
}
