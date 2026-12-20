#nullable enable
// The dispatcher of .NET on that of FerroUI. The objects, the waits and the awaits are those of Avalonia, linked; the order, the
// loops and the clock are FerroUI's: each job has a place among FerroUI's own, by its priority.
using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using System.Threading;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Threading
{
    /// <summary>The jobs of one priority, in their order. One that is taken back keeps the place it has in FerroUI until its turn.</summary>
    internal sealed class PriorityChain(DispatcherPriority priority)
    {
        public DispatcherPriority Priority => priority;
        public int Count { get; set; }
        public DispatcherOperation? First { get; private set; }
        private DispatcherOperation? _last;

        public void Add(DispatcherOperation job) => Add(job, _last);

        /// <summary>Adds a job behind another one of the chain, or as the first.</summary>
        public void Add(DispatcherOperation job, DispatcherOperation? before)
        {
            job.PriorityPrev = before;
            job.PriorityNext = before is null ? First : before.PriorityNext;
            if (job.PriorityNext is { } after) after.PriorityPrev = job;
            else _last = job;
            if (before is null) First = job;
            else before.PriorityNext = job;
        }

        public void Remove(DispatcherOperation job)
        {
            if (job.PriorityPrev is { } before) before.PriorityNext = job.PriorityNext;
            else First = job.PriorityNext;
            if (job.PriorityNext is { } after) after.PriorityPrev = job.PriorityPrev;
            else _last = job.PriorityPrev;
            job.PriorityPrev = job.PriorityNext = null;
        }
    }

    /// <summary>The jobs of a dispatcher by priority. On the thread of FerroUI each has its place there, and what comes next is FerroUI's
    /// to say. Every member is called with the lock of the dispatcher.</summary>
    internal sealed class DispatcherPriorityQueue
    {
        private readonly PriorityChain?[] _chains = new PriorityChain?[DispatcherPriority.MaxValue - DispatcherPriority.Inactive + 1];
        private DispatcherOperation? _taken, _newest;
        private bool _hasUnplaced;

        /// <summary>The turns of FerroUI, on its thread.</summary>
        public FerroTurns? Turns { get; set; }

        public DispatcherPriority MaxPriority
        {
            get
            {
                for (int i = _chains.Length - 1; i >= 0; i--) if (_chains[i] is { Count: > 0 } chain) return chain.Priority;
                return DispatcherPriority.Invalid;
            }
        }

        public void Enqueue(DispatcherPriority priority, DispatcherOperation job)
        {
            job.SequentialPrev = _newest;
            if (_newest != null) _newest.SequentialNext = job;
            _newest = job;
            Enqueue(ChainOf(priority), priority, job, null);
        }

        private PriorityChain ChainOf(DispatcherPriority priority) => _chains[priority - DispatcherPriority.Inactive] ??= new PriorityChain(priority);

        private void Enqueue(PriorityChain chain, DispatcherPriority priority, DispatcherOperation job, DispatcherOperation? older)
        {
            if (job == _newest) chain.Add(job);
            else chain.Add(job, older);
            chain.Count++;
            job.Chain = chain;
            if (Turns != null && priority >= DispatcherPriority.MinimumActiveValue && !FerroJobs.Place(priority.Value)) _hasUnplaced = true;
        }

        public void RemoveItem(DispatcherOperation job)
        {
            if (job.Chain is null) return;
            if (job.SequentialPrev is { } older) older.SequentialNext = job.SequentialNext;
            if (job.SequentialNext is { } newer) newer.SequentialPrev = job.SequentialPrev;
            else _newest = job.SequentialPrev;
            job.SequentialPrev = job.SequentialNext = null;
            LeaveChain(job);
        }

        private void LeaveChain(DispatcherOperation job)
        {
            var chain = job.Chain!;
            job.Chain = null;
            chain.Count--;
            bool isTaken = ReferenceEquals(job, _taken);
            // What a job refers to does not live until the next one.
            if (isTaken) _taken = null;
            if (Turns is null || isTaken || chain.Priority < DispatcherPriority.MinimumActiveValue) chain.Remove(job);
        }

        /// <summary>A job keeps its place among the others by the time it came.</summary>
        public void ChangeItemPriority(DispatcherOperation job, DispatcherPriority priority)
        {
            // Another one keeps the place it had, for the turn that comes.
            if (Turns != null && job.Chain is { } old && old.Priority >= DispatcherPriority.MinimumActiveValue) old.Add(new FerroTurns(job.Dispatcher), job);
            _taken = job;
            LeaveChain(job);
            var chain = ChainOf(priority);
            var older = job.SequentialPrev;
            while (older != null && older.Chain != chain) older = older.SequentialPrev;
            Enqueue(chain, priority, job, older);
        }

        /// <summary>The job whose turn has come: the first of its priority. Null: it was taken back.</summary>
        public DispatcherOperation? Take(int priority)
        {
            if (_chains[priority - DispatcherPriority.Inactive] is not { First: { } job } chain) return null;
            _taken = job;
            if (job.Chain != null) return job;
            chain.Remove(job);
            return null;
        }

        /// <summary>What runs next: the turns of FerroUI while it has jobs, its own and those with a place there.</summary>
        public DispatcherOperation? Peek()
        {
            if (Turns?.Next() is { } turns) return turns;
            for (int i = _chains.Length - 1; i >= 0; i--)
                if (_chains[i] is { Count: > 0 } chain)
                    while (chain.First is { } job)
                    {
                        _taken = job;
                        if (job.Chain != null) return job;
                        chain.Remove(job);
                    }
            return null;
        }

        /// <summary>Gives the jobs from before FerroUI ran any their places.</summary>
        public void PlaceAll(bool all)
        {
            if (!all && !_hasUnplaced) return;
            _hasUnplaced = false;
            foreach (var job in PeekAll())
                if (job.Priority >= DispatcherPriority.MinimumActiveValue && !FerroJobs.Place(job.Priority.Value)) _hasUnplaced = true;
        }

        public List<DispatcherOperation> PeekAll()
        {
            var jobs = new List<DispatcherOperation>();
            for (int i = _chains.Length - 1; i >= 0; i--)
                for (var job = _chains[i]?.First; job != null; job = job.PriorityNext)
                    if (job.Chain != null) jobs.Add(job);
            return jobs;
        }

        public void Clear()
        {
            foreach (var job in PeekAll()) RemoveItem(job);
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
        /// <summary>Whether access from another thread is an error: always, as in Avalonia.</summary>
        internal bool HasStrictThreadAffinity => true;

#pragma warning disable CA2255 // the dispatcher has to hear of FerroUI before an application calls anything
        [ModuleInitializer]
        internal static void Listen()
        {
            FerroNative.WhenStarted(UseFerro);
        }
#pragma warning restore CA2255

        /// <summary>FerroUI runs on this thread: the dispatcher of the thread is its, and no other thread is the UI thread.</summary>
        private static void UseFerro()
        {
            if (!FerroNative.IsUiThread) return;
            // Another thread that asked first after a reset of the tests gives the place back.
            lock (s_globalLock)
                if (s_uiThread is { } other && !other.CheckAccess()) s_uiThread = CurrentDispatcher;
            var dispatcher = UIThread;
            if (!dispatcher.CheckAccess() || dispatcher._initialized && dispatcher._impl is not FerroDispatcherImpl) return;
            bool hasLoops = FerroJobs.HasLoops, isNew = dispatcher._queue.Turns is null;
            if (isNew)
            {
                dispatcher._queue.Turns = new FerroTurns(dispatcher);
                FerroJobs.Turn = dispatcher.RunTurn;
            }
            if (dispatcher._impl is not FerroDispatcherImpl || hasLoops != dispatcher.SupportsRunLoops)
                dispatcher.ReplaceImplementation(hasLoops ? new FerroLoopDispatcherImpl() : new FerroDispatcherImpl());
            lock (dispatcher.InstanceLock) dispatcher._queue.PlaceAll(isNew);
        }

        private void RunTurn(int priority)
        {
            DispatcherOperation? job;
            lock (InstanceLock) job = _queue.Take(priority);
            if (job != null) ExecuteJob(job);
        }
    }
}
