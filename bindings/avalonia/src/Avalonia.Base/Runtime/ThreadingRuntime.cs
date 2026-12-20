#nullable enable
// What await, tasks and loops inside a loop do on the thread of the user interface.
using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using System.Runtime.ExceptionServices;
using System.Threading;
using System.Threading.Tasks;
using Avalonia.Platform;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Threading
{
    /// <summary>Brings what follows an await back to the thread of a dispatcher.</summary>
    public partial class AvaloniaSynchronizationContext
    {
        private readonly Dispatcher _dispatcher;
        private readonly DispatcherPriority _priority;

        public AvaloniaSynchronizationContext() : this(DispatcherPriority.Default) { }
        public AvaloniaSynchronizationContext(DispatcherPriority priority) : this(Dispatcher.CurrentDispatcher, priority) { }
        public AvaloniaSynchronizationContext(Dispatcher dispatcher, DispatcherPriority priority) => (_dispatcher, _priority) = (dispatcher, priority);

        public static void InstallIfNeeded()
        {
            if (AutoInstall && Current is not AvaloniaSynchronizationContext) SetSynchronizationContext(new AvaloniaSynchronizationContext(Dispatcher.UIThread, DispatcherPriority.Default));
        }

        public override void Post(SendOrPostCallback d, object? state) => _dispatcher.Post(d, state, _priority);

        public override void Send(SendOrPostCallback d, object? state)
        {
            if (_dispatcher.CheckAccess()) d(state);
            else _dispatcher.Invoke(() => d(state), DispatcherPriority.Send);
        }

        public override SynchronizationContext CreateCopy() => new AvaloniaSynchronizationContext(_dispatcher, _priority);
        public TaskScheduler ToTaskScheduler() => _dispatcher.ToTaskScheduler(_priority);

        public static RestoreContext Ensure(DispatcherPriority priority) => Ensure(Dispatcher.CurrentDispatcher, priority);

        public static RestoreContext Ensure(Dispatcher dispatcher, DispatcherPriority priority)
        {
            if (Current is AvaloniaSynchronizationContext known && known._priority == priority && ReferenceEquals(known._dispatcher, dispatcher)) return default;
            var before = Current;
            SetSynchronizationContext(new AvaloniaSynchronizationContext(dispatcher, priority));
            return new RestoreContext(before);
        }

        public partial struct RestoreContext
        {
            private readonly SynchronizationContext? _before;
            private bool _isNeeded;

            internal RestoreContext(SynchronizationContext? before) => (_before, _isNeeded) = (before, true);

            public void Dispose()
            {
                if (!_isNeeded) return;
                SetSynchronizationContext(_before);
                _isNeeded = false;
            }
        }
    }

    public partial class Dispatcher
    {
        private static long s_frames;
        private static int s_drivers;
        private static Action? s_endLoop;
        private static System.Runtime.ExceptionServices.ExceptionDispatchInfo? s_failure;
        private readonly List<DispatcherFrame> _frames = new();
        private int _disabled;

        public bool SupportsRunLoops => IsNative;
        public IDispatcherImpl? PlatformImpl => null;
        private bool IsNative => ReferenceEquals(this, s_ui) && FerroNative.IsAvailable && FerroNative.IsUiThread;

        /// <summary>Gives a job its place among those of FerroUI, which runs it in its turn: one of .NET waits for what FerroUI has of a
        /// higher priority, and FerroUI for .NET.</summary>
        private static unsafe void Place(int priority)
        {
            if (FerroNative.IsAvailable) FerroImports.PostJob(priority, &RunPlaced);
        }

        /// <summary>FerroUI begins: what was queued before gets its place.</summary>
        internal void PlaceAll()
        {
            int[] waiting;
            lock (_queueLock) waiting = _queue.ConvertAll(static job => job.Priority).ToArray();
            foreach (int priority in waiting) Place(priority);
        }

        [System.Runtime.InteropServices.UnmanagedCallersOnly(CallConvs = [typeof(System.Runtime.CompilerServices.CallConvCdecl)])]
        private static void RunPlaced(int priority)
        {
            // Nothing runs after a job that failed until who runs the jobs has heard of it.
            if (s_failure is not null) return;
            try
            {
                if (s_ui.TryDequeueJob(priority) is not { } job) return;
                s_ui.Run(job);
                FerroCulture.Send();
            }
            catch (Exception e)
            {
                if (s_drivers == 0) { Console.Error.WriteLine($"FerroUI.Avalonia: a job failed: {e}"); return; }
                s_failure = System.Runtime.ExceptionServices.ExceptionDispatchInfo.Capture(e);
                s_endLoop?.Invoke();
            }
        }

        /// <summary>Has FerroUI run jobs, and throws what one of .NET threw where the caller can catch it.</summary>
        private void Drive(Action run, Action? end)
        {
            var outer = s_endLoop;
            s_endLoop = end;
            s_drivers++;
            try { run(); }
            finally
            {
                s_drivers--;
                s_endLoop = outer;
            }
            if (s_failure is not { } failure) return;
            s_failure = null;
            PlaceAll();
            failure.Throw();
        }

        private void RunNativeJobs(int least)
        {
            FerroSharedRing.FlushIfPending();
            FerroHandleRegistry.DrainPendingReleases();
            FerroCulture.Send();
            Drive(() => FerroImports.RunJobsTo(least), null);
        }

        /// <summary>Runs the loop of the platform until the frame ends. False where it has none inside its own.</summary>
        private bool PushNativeFrame(DispatcherFrame frame)
        {
            if (!IsNative) return false;
            long number = Interlocked.Increment(ref s_frames);
            frame.Ended = () => Post(() => FerroImports.EndFrame(number), DispatcherPriority.Send);
            _frames.Add(frame);
            try
            {
                int status = 0;
                Drive(() => status = FerroImports.PushFrame(number), () => FerroImports.EndFrame(number));
                return status == 0;
            }
            finally
            {
                _frames.Remove(frame);
                frame.Ended = null;
            }
        }

        public void MainLoop(CancellationToken cancellationToken)
        {
            if (cancellationToken.IsCancellationRequested) return;
            var frame = new DispatcherFrame();
            using (cancellationToken.Register(() => frame.Continue = false)) PushFrame(frame);
        }

        public void ExitAllFrames()
        {
            VerifyAccess();
            foreach (var frame in _frames.ToArray()) if (frame.ExitWhenRequested) frame.Continue = false;
        }

        public void InvokeShutdown() => Invoke(ExitAllFrames, DispatcherPriority.Send);
        public void BeginInvokeShutdown(DispatcherPriority priority) => Post(InvokeShutdown, priority);

        public bool HasJobsWithPriority(DispatcherPriority priority)
        {
            lock (_queueLock) return _queue.Exists(job => job.Priority >= priority.Value);
        }

        public static Dispatcher? FromThread(Thread thread)
        {
            ArgumentNullException.ThrowIfNull(thread);
            return ReferenceEquals(thread, Thread.CurrentThread) ? CurrentDispatcher : null;
        }

        public void Invoke(Action callback, DispatcherPriority priority, CancellationToken cancellationToken) => Invoke(callback, priority, cancellationToken, Timeout.InfiniteTimeSpan);

        public void Invoke(Action callback, DispatcherPriority priority, CancellationToken cancellationToken, TimeSpan timeout)
            => Invoke(() => { callback(); return true; }, priority, cancellationToken, timeout);

        public TResult Invoke<TResult>(Func<TResult> callback, DispatcherPriority priority, CancellationToken cancellationToken) => Invoke(callback, priority, cancellationToken, Timeout.InfiniteTimeSpan);

        public TResult Invoke<TResult>(Func<TResult> callback, DispatcherPriority priority, CancellationToken cancellationToken, TimeSpan timeout)
        {
            ArgumentNullException.ThrowIfNull(callback);
            cancellationToken.ThrowIfCancellationRequested();
            if (CheckAccess() && priority == DispatcherPriority.Send) return callback();
            var operation = InvokeAsync(callback, priority, cancellationToken);
            operation.Wait(timeout);
            if (operation.Status is not (DispatcherOperationStatus.Completed or DispatcherOperationStatus.Aborted))
            {
                operation.Abort();
                throw new TimeoutException();
            }
            return operation.GetTask().GetAwaiter().GetResult();
        }

        /// <summary>Asks the application about an exception of a job. False: nobody handled it.</summary>
        private bool Handle(Exception e)
        {
            var filter = new DispatcherUnhandledExceptionFilterEventArgs(this, e);
            UnhandledExceptionFilter?.Invoke(this, filter);
            if (!filter.RequestCatch) return false;
            var args = new DispatcherUnhandledExceptionEventArgs(this, e);
            UnhandledException?.Invoke(this, args);
            return args.Handled;
        }

        private void Run(QueuedJob job)
        {
            if (UnhandledException is null && UnhandledExceptionFilter is null)
            {
                InvokeWithLiveUiCulture(job.Work, job.Context);
                return;
            }
            try { InvokeWithLiveUiCulture(job.Work, job.Context); }
            catch (Exception e) when (Handle(e)) { }
        }

        /// <summary>Nothing runs inside a wait while this is held.</summary>
        public DispatcherProcessingDisabled DisableProcessing()
        {
            VerifyAccess();
            _disabled++;
            return new DispatcherProcessingDisabled(this);
        }

        public partial struct DispatcherProcessingDisabled
        {
            private Dispatcher? _of;
            internal DispatcherProcessingDisabled(Dispatcher of) => _of = of;

            public void Dispose()
            {
                if (_of is { } of) of._disabled--;
                _of = null;
            }
        }

        public DispatcherPriorityAwaitable Resume() => Resume(DispatcherPriority.Background);
        public DispatcherPriorityAwaitable Resume(DispatcherPriority priority) => new(this, null, priority);
        public static DispatcherPriorityAwaitable Yield() => Yield(DispatcherPriority.Background);

        public static DispatcherPriorityAwaitable Yield(DispatcherPriority priority)
            => CurrentDispatcher is { } current && current.CheckAccess() ? current.Resume(priority) : throw new InvalidOperationException("The current thread has no dispatcher to yield to.");

        public DispatcherPriorityAwaitable AwaitWithPriority(Task task, DispatcherPriority priority) => new(this, task, priority);
        public DispatcherPriorityAwaitable<T> AwaitWithPriority<T>(Task<T> task, DispatcherPriority priority) => new(this, task, priority);

        public TaskScheduler ToTaskScheduler() => ToTaskScheduler(DispatcherPriority.Default);
        public TaskScheduler ToTaskScheduler(DispatcherPriority priority) => new Scheduler(this, priority);

        private sealed class Scheduler(Dispatcher dispatcher, DispatcherPriority priority) : TaskScheduler
        {
            public override int MaximumConcurrencyLevel => 1;
            protected override void QueueTask(Task task) => dispatcher.Post(() => TryExecuteTask(task), priority);
            protected override bool TryExecuteTaskInline(Task task, bool taskWasPreviouslyQueued) => dispatcher.CheckAccess() && TryExecuteTask(task);
            protected override IEnumerable<Task>? GetScheduledTasks() => null;
        }
    }

    public partial class DispatcherFrame
    {
        internal Action? Ended { get; set; }
    }

    public partial class DispatcherEventArgs
    {
        private protected DispatcherEventArgs(Dispatcher dispatcher) => Dispatcher = dispatcher;
        public Dispatcher? Dispatcher { get; }
    }

    public sealed partial class DispatcherUnhandledExceptionEventArgs
    {
        internal DispatcherUnhandledExceptionEventArgs(Dispatcher dispatcher, Exception exception) : base(dispatcher) => Exception = exception;
        public Exception Exception { get; } = null!;
    }

    public sealed partial class DispatcherUnhandledExceptionFilterEventArgs
    {
        internal DispatcherUnhandledExceptionFilterEventArgs(Dispatcher dispatcher, Exception exception) : base(dispatcher) => (Exception, RequestCatch) = (exception, true);
        public Exception Exception { get; } = null!;
        public bool RequestCatch { get; set; }
    }

    public partial struct DispatcherPriorityAwaitable(Dispatcher dispatcher, Task? task, DispatcherPriority priority)
    {
        public DispatcherPriorityAwaiter GetAwaiter() => new(dispatcher, task, priority);
    }

    public partial struct DispatcherPriorityAwaitable<T>(Dispatcher dispatcher, Task<T> task, DispatcherPriority priority)
    {
        public DispatcherPriorityAwaiter<T> GetAwaiter() => new(dispatcher, task, priority);
    }

    public partial struct DispatcherPriorityAwaiter(Dispatcher dispatcher, Task? task, DispatcherPriority priority)
    {
        public bool IsCompleted => false;
        public void GetResult() => task?.GetAwaiter().GetResult();
        public void OnCompleted(Action continuation) => Continue(dispatcher, task, priority, continuation);

        internal static void Continue(Dispatcher dispatcher, Task? task, DispatcherPriority priority, Action continuation)
        {
            if (task is null || task.IsCompleted) dispatcher.Post(continuation, priority);
            else task.ConfigureAwait(false).GetAwaiter().OnCompleted(() => dispatcher.Post(continuation, priority));
        }
    }

    public partial struct DispatcherPriorityAwaiter<T>(Dispatcher dispatcher, Task<T> task, DispatcherPriority priority)
    {
        public bool IsCompleted => false;
        public T GetResult() => task.GetAwaiter().GetResult();
        public void OnCompleted(Action continuation) => DispatcherPriorityAwaiter.Continue(dispatcher, task, priority, continuation);
    }
}

namespace Avalonia
{
    public readonly partial struct PixelVector
    {
        public double Length => Math.Sqrt((double)X * X + (double)Y * Y);
        public bool NearlyEquals(PixelVector other) => Equals(other);
        public override string ToString() => string.Create(System.Globalization.CultureInfo.InvariantCulture, $"{X}, {Y}");
        public PixelVector WithX(int x) => new(x, Y);
        public PixelVector WithY(int y) => new(X, y);
        public static PixelVector operator +(PixelVector a, PixelVector b) => new(a.X + b.X, a.Y + b.Y);
        public static PixelVector operator -(PixelVector a, PixelVector b) => new(a.X - b.X, a.Y - b.Y);
        public static PixelVector operator -(PixelVector a) => new(-a.X, -a.Y);
        public static PixelVector operator /(PixelVector vector, int scale) => new(vector.X / scale, vector.Y / scale);
        public static PixelVector operator *(PixelVector vector, int scale) => new(vector.X * scale, vector.Y * scale);
        public static int operator *(PixelVector a, PixelVector b) => a.X * b.X + a.Y * b.Y;
        public static explicit operator PixelPoint(PixelVector a) => new(a.X, a.Y);
    }
}
