#nullable enable
using System;
using System.Runtime.CompilerServices;
using System.Threading;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Media.Imaging;
using Avalonia.Platform;
using Avalonia.VisualTree;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Headless
{
    public partial class AvaloniaHeadlessPlatformOptions
    {
        public AvaloniaHeadlessPlatformOptions() { }
        public int Fps { get; set; } = 60;
        public PixelFormat FrameBufferFormat { get; set; } = PixelFormats.Bgra8888;
        public bool OverlayPopups { get; set; }
        public bool ShouldRenderOnUIThread { get; set; } = true;
        public bool SupportsWindowPositioning { get; set; } = true;
        public bool UseHeadlessDrawing { get; set; } = true;
        public bool UseLogicalDesktopCoordinates { get; set; }
        public bool? UseSharedMouseDevice { get; set; }
    }

    public static partial class AvaloniaHeadlessPlatform
    {
        internal static AvaloniaHeadlessPlatformOptions ActiveOptions { get; set; } = new();
        public static void ForceRenderTimerTick(int count = 1) => FerroBackendHost.HeadlessTick(count);
    }

    public static partial class AvaloniaHeadlessPlatformExtensions
    {
        public static AppBuilder UseHeadless(this AppBuilder builder, AvaloniaHeadlessPlatformOptions opts)
        {
            var effective = opts ?? new AvaloniaHeadlessPlatformOptions();
            AvaloniaHeadlessPlatform.ActiveOptions = effective;
            TopLevel.SupportsWindowPositioningProvider = () => AvaloniaHeadlessPlatform.ActiveOptions.SupportsWindowPositioning;
            TopLevel.UseLogicalDesktopCoordinatesProvider = () => AvaloniaHeadlessPlatform.ActiveOptions.UseLogicalDesktopCoordinates;

            FerroBackendHost.ConfiguredWindowing = FerroWindowingBackend.Headless;
            if (effective.UseHeadlessDrawing)
                FerroBackendHost.ConfiguredRenderer = FerroRenderingBackend.HeadlessStub;
            else if (FerroBackendHost.ConfiguredRenderer == FerroRenderingBackend.Auto)
                FerroBackendHost.ConfiguredRenderer = FerroRenderingBackend.VelloCpu;

            return builder
                .UseWindowingSubsystem(() => FerroBackendHost.Initialize(FerroWindowingBackend.Headless, FerroBackendHost.ConfiguredRenderer), "FerroUI.Headless")
                .UseRenderingSubsystem(() => { }, "FerroUI.HeadlessRenderer");
        }
    }

    public static partial class HeadlessWindowExtensions
    {
        private static int s_contacts;

        public static unsafe WriteableBitmap? CaptureRenderedFrame(this TopLevel topLevel)
        {
            if (topLevel is null) return null;
            var h = topLevel.FerroHandle;
            if (h == 0 || !FerroNative.IsAvailable) return null;

            FerroSharedRing.GetOrInit().Flush();
            if (topLevel is Window w)
            {
                if (!w.IsShown) w.Show();
                else w.UpdateLayout();
            }

            if (FerroBackendHost.TryCaptureFramebuffer(h, out var fb) && fb.Data != null && fb.Width > 0 && fb.Height > 0)
            {
                var dpi = 96.0 * topLevel.RenderScaling;
                // Copy FerroUI's shared-memory framebuffer into an owned WriteableBitmap snapshot
                return new WriteableBitmap(
                    fb.Format == 2 ? PixelFormats.Rgba8888 : PixelFormats.Bgra8888,
                    AlphaFormat.Unpremul,
                    (nint)fb.Data,
                    new PixelSize((int)fb.Width, (int)fb.Height),
                    new Vector(dpi, dpi),
                    (int)fb.Stride);
            }
            return null;
        }

        public static WriteableBitmap? GetLastRenderedFrame(this TopLevel topLevel) => CaptureRenderedFrame(topLevel);

        public static void SetRenderScaling(this TopLevel topLevel, double scaling)
        {
            if (topLevel is null) throw new ArgumentNullException(nameof(topLevel));
            topLevel.SetRenderScalingInternal(scaling);
        }

        public static void MouseDown(this TopLevel topLevel, Point point, MouseButton button, RawInputModifiers modifiers = RawInputModifiers.None)
            => FerroElementBridge.HeadlessMouse(Prepare(topLevel), 1, point.X, point.Y, (int)button, (int)modifiers);

        public static void MouseMove(this TopLevel topLevel, Point point, RawInputModifiers modifiers = RawInputModifiers.None)
            => FerroElementBridge.HeadlessMouse(Prepare(topLevel), 2, point.X, point.Y, 0, (int)modifiers);

        public static void MouseUp(this TopLevel topLevel, Point point, MouseButton button, RawInputModifiers modifiers = RawInputModifiers.None)
            => FerroElementBridge.HeadlessMouse(Prepare(topLevel), 3, point.X, point.Y, (int)button, (int)modifiers);

        public static void MouseWheel(this TopLevel topLevel, Point point, Vector delta, RawInputModifiers modifiers = RawInputModifiers.None)
            => FerroElementBridge.HeadlessWheel(Prepare(topLevel), point.X, point.Y, delta.X, delta.Y, (int)modifiers);

        public static void DragDrop(this TopLevel topLevel, Point point, Avalonia.Input.Raw.RawDragEventType type, IDataTransfer data, DragDropEffects effects, RawInputModifiers modifiers = RawInputModifiers.None)
        {
            var handle = Prepare(topLevel);
            var before = Avalonia.Input.DragDrop.Dragged;
            Avalonia.Input.DragDrop.Dragged = data;
            var native = FerroData.Make(data);
            try
            {
                FerroImports.HeadlessDrag(handle, (int)type, point.X, point.Y, native, (int)effects, (int)modifiers);
            }
            finally
            {
                FerroImports.DataRelease(native);
                Avalonia.Input.DragDrop.Dragged = before;
            }
        }

        public static void KeyPress(this TopLevel topLevel, Key key, RawInputModifiers modifiers, PhysicalKey physicalKey, string? keySymbol)
            => FerroElementBridge.HeadlessKey(Prepare(topLevel), true, (int)key, (int)physicalKey, (int)modifiers, keySymbol);

        public static void KeyPressQwerty(this TopLevel topLevel, PhysicalKey physicalKey, RawInputModifiers modifiers)
            => FerroElementBridge.HeadlessKey(Prepare(topLevel), true, 0, (int)physicalKey, (int)modifiers, null);

        public static void KeyRelease(this TopLevel topLevel, Key key, RawInputModifiers modifiers, PhysicalKey physicalKey, string? keySymbol)
            => FerroElementBridge.HeadlessKey(Prepare(topLevel), false, (int)key, (int)physicalKey, (int)modifiers, keySymbol);

        public static void KeyReleaseQwerty(this TopLevel topLevel, PhysicalKey physicalKey, RawInputModifiers modifiers)
            => FerroElementBridge.HeadlessKey(Prepare(topLevel), false, 0, (int)physicalKey, (int)modifiers, null);

        public static void KeyTextInput(this TopLevel topLevel, string text) => FerroElementBridge.HeadlessText(Prepare(topLevel), text);

        public static IHeadlessTouchPointer TouchBegin(this TopLevel topLevel, Point point, RawInputModifiers modifiers = RawInputModifiers.None)
        {
            var contact = new Contact(Prepare(topLevel), ++s_contacts);
            FerroElementBridge.HeadlessTouch(contact.Window, 1, contact.Number, point.X, point.Y, (int)modifiers);
            return contact;
        }

        public static void TouchMove(this TopLevel topLevel, IHeadlessTouchPointer touchPointer, Point point, RawInputModifiers modifiers = RawInputModifiers.None)
        {
            if (touchPointer is Contact { IsEnded: false } contact) FerroElementBridge.HeadlessTouch(Prepare(topLevel), 2, contact.Number, point.X, point.Y, (int)modifiers);
        }

        public static void TouchEnd(this TopLevel topLevel, IHeadlessTouchPointer touchPointer, Point point, RawInputModifiers modifiers = RawInputModifiers.None)
        {
            if (touchPointer is not Contact { IsEnded: false } contact) return;
            contact.IsEnded = true;
            FerroElementBridge.HeadlessTouch(Prepare(topLevel), 3, contact.Number, point.X, point.Y, (int)modifiers);
        }

        private sealed class Contact(ulong window, int number) : IHeadlessTouchPointer
        {
            public ulong Window => window;
            public int Number => number;
            public bool IsEnded { get; set; }

            public void Dispose()
            {
                if (IsEnded) return;
                IsEnded = true;
                FerroElementBridge.HeadlessTouch(window, 4, number, 0, 0, 0);
            }
        }

        /// <summary>The window, laid out: the input finds its elements where they are drawn.</summary>
        private static ulong Prepare(TopLevel topLevel)
        {
            ArgumentNullException.ThrowIfNull(topLevel);
            topLevel.UpdateLayout();
            return topLevel.FerroHandle;
        }
    }

#pragma warning disable CS0628
    public sealed partial class AvaloniaTestApplicationAttribute
    {
        public AvaloniaTestApplicationAttribute(Type appBuilderEntryPointType)
        {
            AppBuilderEntryPointType = appBuilderEntryPointType;
        }

        protected internal AvaloniaTestApplicationAttribute()
        {
            AppBuilderEntryPointType = typeof(Application);
        }

        public Type AppBuilderEntryPointType { get; }
    }

    public sealed partial class AvaloniaTestIsolationAttribute
    {
        public AvaloniaTestIsolationAttribute(AvaloniaTestIsolationLevel isolationLevel)
        {
            IsolationLevel = isolationLevel;
        }

        protected internal AvaloniaTestIsolationAttribute()
        {
            IsolationLevel = AvaloniaTestIsolationLevel.PerAssembly;
        }

        public AvaloniaTestIsolationLevel IsolationLevel { get; }
    }

    public sealed partial class HeadlessUnitTestSession
    {
        private static readonly System.Threading.Lock s_lock = new();
        private static HeadlessUnitTestSession? s_sharedSession;
        private static readonly System.Collections.Concurrent.BlockingCollection<Action> s_uiQueue = new();
        private static System.Threading.Thread? s_uiThread;
        private static int s_uiThreadId;
        private static bool s_backendInitialized;
        private static readonly FerroUiThreadSyncContext s_syncContext = new();

        private readonly Type _entryPointType;

        private sealed class FerroUiThreadSyncContext : System.Threading.SynchronizationContext
        {
            public override void Post(System.Threading.SendOrPostCallback d, object? state)
            {
                s_uiQueue.Add(() => d(state));
            }

            public override void Send(System.Threading.SendOrPostCallback d, object? state)
            {
                if (Environment.CurrentManagedThreadId == s_uiThreadId)
                {
                    d(state);
                    return;
                }
                using var mre = new System.Threading.ManualResetEventSlim(false);
                Exception? captured = null;
                s_uiQueue.Add(() =>
                {
                    try { d(state); }
                    catch (Exception ex) { captured = ex; }
                    finally { mre.Set(); }
                });
                mre.Wait();
                if (captured != null)
                    System.Runtime.ExceptionServices.ExceptionDispatchInfo.Capture(captured).Throw();
            }
        }

        protected internal HeadlessUnitTestSession() : this(typeof(Application)) { }

        private HeadlessUnitTestSession(Type entryPointType)
        {
            _entryPointType = entryPointType ?? typeof(Application);
            EnsureUiThreadRunning();
        }

        private static void EnsureUiThreadRunning()
        {
            lock (s_lock)
            {
                if (s_uiThread != null) return;
                using var ready = new System.Threading.ManualResetEventSlim(false);
                s_uiThread = new System.Threading.Thread(() =>
                {
                    s_uiThreadId = Environment.CurrentManagedThreadId;
                    System.Threading.SynchronizationContext.SetSynchronizationContext(s_syncContext);
                    Avalonia.Threading.Dispatcher.UiPostBridge = action => s_uiQueue.Add(action);
                    ready.Set();
                    foreach (var work in s_uiQueue.GetConsumingEnumerable())
                    {
                        try
                        {
                            System.Threading.SynchronizationContext.SetSynchronizationContext(s_syncContext);
                            work();
                        }
                        catch
                        {
                            // Individual work items propagate exceptions through their TaskCompletionSource
                        }
                    }
                })
                {
                    Name = "FerroUI-Headless-Test-UI",
                    IsBackground = true,
                };
                s_uiThread.Start();
                ready.Wait();
            }
        }

        private void EnsureAppInitializedOnUiThread()
        {
            if (s_backendInitialized) return;
            s_backendInitialized = true;
            try
            {
                var buildMethod = _entryPointType.GetMethod(
                    "BuildAvaloniaApp",
                    System.Reflection.BindingFlags.Public | System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Static);
                if (buildMethod != null && buildMethod.Invoke(null, null) is AppBuilder builder)
                {
                    builder.SetupWithoutStarting();
                }
                else if (FerroNative.IsAvailable)
                {
                    FerroBackendHost.Initialize(FerroWindowingBackend.Headless, FerroRenderingBackend.Skia, FerroThemeKind.Simple);
                }
            }
            catch
            {
                if (FerroNative.IsAvailable)
                    FerroBackendHost.Initialize(FerroWindowingBackend.Headless, FerroRenderingBackend.Skia, FerroThemeKind.Simple);
            }
            if (FerroNative.IsAvailable)
            {
                FerroBackendHost.Initialize(FerroWindowingBackend.Headless, FerroRenderingBackend.Skia, FerroThemeKind.Simple);
            }
        }

        public static HeadlessUnitTestSession GetOrStartForAssembly(System.Reflection.Assembly assembly)
        {
            lock (s_lock)
            {
                if (s_sharedSession != null) return s_sharedSession;
                var attr = (AvaloniaTestApplicationAttribute?)Attribute.GetCustomAttribute(
                    assembly, typeof(AvaloniaTestApplicationAttribute));
                s_sharedSession = new HeadlessUnitTestSession(attr?.AppBuilderEntryPointType ?? typeof(Application));
                return s_sharedSession;
            }
        }

        public static HeadlessUnitTestSession StartNew(Type entryPointType)
            => StartNew(entryPointType, AvaloniaTestIsolationLevel.PerAssembly);

        public static HeadlessUnitTestSession StartNew(Type entryPointType, AvaloniaTestIsolationLevel isolationLevel)
        {
            lock (s_lock)
            {
                if (s_sharedSession != null) return s_sharedSession;
                s_sharedSession = new HeadlessUnitTestSession(entryPointType);
                return s_sharedSession;
            }
        }

        public System.Threading.Tasks.Task Dispatch(Action action, System.Threading.CancellationToken cancellationToken)
        {
            return Dispatch(() => { action(); return true; }, cancellationToken);
        }

        public System.Threading.Tasks.Task<TResult> Dispatch<TResult>(Func<TResult> action, System.Threading.CancellationToken cancellationToken)
        {
            if (Environment.CurrentManagedThreadId == s_uiThreadId)
            {
                EnsureAppInitializedOnUiThread();
                try
                {
                    return System.Threading.Tasks.Task.FromResult(action());
                }
                catch (Exception ex)
                {
                    return System.Threading.Tasks.Task.FromException<TResult>(ex);
                }
            }

            var tcs = new System.Threading.Tasks.TaskCompletionSource<TResult>(
                System.Threading.Tasks.TaskCreationOptions.RunContinuationsAsynchronously);
            s_uiQueue.Add(() =>
            {
                if (cancellationToken.IsCancellationRequested)
                {
                    tcs.TrySetCanceled(cancellationToken);
                    return;
                }
                try
                {
                    EnsureAppInitializedOnUiThread();
                    var res = action();
                    FerroHandleRegistry.DrainPendingReleases();
                    tcs.TrySetResult(res);
                }
                catch (Exception ex)
                {
                    tcs.TrySetException(ex);
                }
            });
            return tcs.Task;
        }

        public System.Threading.Tasks.Task<TResult> Dispatch<TResult>(Func<System.Threading.Tasks.Task<TResult>> action, System.Threading.CancellationToken cancellationToken)
        {
            if (Environment.CurrentManagedThreadId == s_uiThreadId)
            {
                EnsureAppInitializedOnUiThread();
                return action();
            }

            var tcs = new System.Threading.Tasks.TaskCompletionSource<TResult>(
                System.Threading.Tasks.TaskCreationOptions.RunContinuationsAsynchronously);
            s_uiQueue.Add(async () =>
            {
                if (cancellationToken.IsCancellationRequested)
                {
                    tcs.TrySetCanceled(cancellationToken);
                    return;
                }
                try
                {
                    EnsureAppInitializedOnUiThread();
                    var res = await action();
                    FerroHandleRegistry.DrainPendingReleases();
                    tcs.TrySetResult(res);
                }
                catch (Exception ex)
                {
                    tcs.TrySetException(ex);
                }
            });
            return tcs.Task;
        }

        public void Dispose() { }
        public System.Threading.Tasks.ValueTask DisposeAsync() => System.Threading.Tasks.ValueTask.CompletedTask;
    }
}
