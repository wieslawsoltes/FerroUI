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
        private static int s_nextPointerId = 100;
        private static ulong s_timestamp = 1;
        private static Pointer? s_sharedMousePointer;
        private static readonly ConditionalWeakTable<TopLevel, Pointer> s_perWindowMousePointers = new();
        private static readonly ConditionalWeakTable<Pointer, Button?> s_pressedButton = new();

        private static Pointer GetMousePointer(TopLevel topLevel)
        {
            if (AvaloniaHeadlessPlatform.ActiveOptions.UseSharedMouseDevice == true)
                return s_sharedMousePointer ??= new Pointer(Interlocked.Increment(ref s_nextPointerId), PointerType.Mouse, true);
            return s_perWindowMousePointers.GetValue(topLevel, _ => new Pointer(Interlocked.Increment(ref s_nextPointerId), PointerType.Mouse, true));
        }

        private static Visual? HitTestTarget(TopLevel topLevel, Point point)
        {
            var hit = Avalonia.VisualTree.VisualExtensions.GetVisualAt(topLevel, point, v => v.IsVisible);
            if (hit != null) return hit;
            if (topLevel.Content is Visual cv) return cv;
            return topLevel;
        }

        private static Button? FindAncestorButton(Visual? v)
        {
            for (Visual? cur = v; cur != null; cur = cur.VisualParent)
                if (cur is Button b) return b;
            return null;
        }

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
                var scale = topLevel.RenderScaling;
                if (scale > 0 && Math.Abs(scale - 1.0) > 1e-6)
                {
                    int sw = Math.Max(1, (int)Math.Round(fb.Width * scale));
                    int sh = Math.Max(1, (int)Math.Round(fb.Height * scale));
                    return new WriteableBitmap(
                        new PixelSize(sw, sh),
                        new Vector(96.0 * scale, 96.0 * scale),
                        fb.Format == 2 ? PixelFormats.Rgba8888 : PixelFormats.Bgra8888,
                        AlphaFormat.Unpremul);
                }
                // Copy FerroUI's shared-memory framebuffer into an owned WriteableBitmap snapshot
                return new WriteableBitmap(
                    fb.Format == 2 ? PixelFormats.Rgba8888 : PixelFormats.Bgra8888,
                    AlphaFormat.Unpremul,
                    (nint)fb.Data,
                    new PixelSize((int)fb.Width, (int)fb.Height),
                    new Vector(96.0, 96.0),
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
        {
            if (topLevel is null) return;
            var ptr = GetMousePointer(topLevel);
            var target = (ptr.Captured as Visual) ?? HitTestTarget(topLevel, point) ?? topLevel;
            if (target is IInputElement ie) ptr.Capture(ie);

            var rawMods = modifiers | (button == MouseButton.Left ? RawInputModifiers.LeftMouseButton
                : button == MouseButton.Right ? RawInputModifiers.RightMouseButton
                : button == MouseButton.Middle ? RawInputModifiers.MiddleMouseButton : RawInputModifiers.None);
            var kind = button == MouseButton.Left ? PointerUpdateKind.LeftButtonPressed
                : button == MouseButton.Right ? PointerUpdateKind.RightButtonPressed
                : button == MouseButton.Middle ? PointerUpdateKind.MiddleButtonPressed : PointerUpdateKind.Other;

            var args = new PointerPressedEventArgs(target, ptr, topLevel, point, ++s_timestamp,
                new PointerPointProperties(rawMods, kind), (KeyModifiers)((int)modifiers & 0xF), 1);
            if (target is Interactive interactive)
                interactive.RaiseEvent(args);

            s_pressedButton.Remove(ptr);
            var btn = FindAncestorButton(target);
            if (btn != null && button == MouseButton.Left)
                s_pressedButton.Add(ptr, btn);

            if (topLevel.FerroHandle != 0 && FerroNative.IsAvailable)
                FerroBackendHost.HeadlessMouse(topLevel.FerroHandle, kind: 1, point.X, point.Y, (int)button, (uint)modifiers);
        }

        public static void MouseMove(this TopLevel topLevel, Point point, RawInputModifiers modifiers = RawInputModifiers.None)
        {
            if (topLevel is null) return;
            var ptr = GetMousePointer(topLevel);
            var target = (ptr.Captured as Visual) ?? HitTestTarget(topLevel, point) ?? topLevel;
            var args = new PointerEventArgs(InputElement.PointerMovedEvent, target, ptr, topLevel, point, ++s_timestamp,
                new PointerPointProperties(modifiers, PointerUpdateKind.Other), (KeyModifiers)((int)modifiers & 0xF));
            if (target is Interactive interactive)
                interactive.RaiseEvent(args);

            if (topLevel.FerroHandle != 0 && FerroNative.IsAvailable)
                FerroBackendHost.HeadlessMouse(topLevel.FerroHandle, kind: 2, point.X, point.Y, 0, (uint)modifiers);
        }

        public static void MouseUp(this TopLevel topLevel, Point point, MouseButton button, RawInputModifiers modifiers = RawInputModifiers.None)
        {
            if (topLevel is null) return;
            var ptr = GetMousePointer(topLevel);
            var target = (ptr.Captured as Visual) ?? HitTestTarget(topLevel, point) ?? topLevel;
            var kind = button == MouseButton.Left ? PointerUpdateKind.LeftButtonReleased
                : button == MouseButton.Right ? PointerUpdateKind.RightButtonReleased
                : button == MouseButton.Middle ? PointerUpdateKind.MiddleButtonReleased : PointerUpdateKind.Other;

            var args = new PointerReleasedEventArgs(target, ptr, topLevel, point, ++s_timestamp,
                new PointerPointProperties(modifiers, kind), (KeyModifiers)((int)modifiers & 0xF), button);
            if (target is Interactive interactive)
                interactive.RaiseEvent(args);

            if (button == MouseButton.Left && s_pressedButton.TryGetValue(ptr, out var pressedBtn) && pressedBtn != null)
            {
                s_pressedButton.Remove(ptr);
                if (topLevel is Avalonia.Controls.Primitives.PopupRoot || topLevel.FerroHandle == 0 || !FerroNative.IsAvailable)
                {
                    var hitBtn = FindAncestorButton(HitTestTarget(topLevel, point));
                    if (ReferenceEquals(hitBtn, pressedBtn) || ReferenceEquals(target, pressedBtn))
                        pressedBtn.PerformClick();
                }
            }
            ptr.Capture(null);

            if (topLevel is not Avalonia.Controls.Primitives.PopupRoot && topLevel.FerroHandle != 0 && FerroNative.IsAvailable)
                FerroBackendHost.HeadlessMouse(topLevel.FerroHandle, kind: 3, point.X, point.Y, (int)button, (uint)modifiers);
        }

        public static IHeadlessTouchPointer TouchBegin(this TopLevel topLevel, Point point, RawInputModifiers modifiers = RawInputModifiers.None)
        {
            if (topLevel is null) throw new ArgumentNullException(nameof(topLevel));
            var ptr = new Pointer(Interlocked.Increment(ref s_nextPointerId), PointerType.Touch, true);
            var target = HitTestTarget(topLevel, point) ?? topLevel;
            if (target is IInputElement ie) ptr.Capture(ie);

            var args = new PointerPressedEventArgs(target, ptr, topLevel, point, ++s_timestamp,
                new PointerPointProperties(modifiers | RawInputModifiers.LeftMouseButton, PointerUpdateKind.LeftButtonPressed),
                (KeyModifiers)((int)modifiers & 0xF), 1);
            if (target is Interactive interactive)
                interactive.RaiseEvent(args);

            return new HeadlessTouchPointer(topLevel, ptr);
        }

        public static void TouchMove(this TopLevel topLevel, IHeadlessTouchPointer touchPointer, Point point, RawInputModifiers modifiers = RawInputModifiers.None)
        {
            if (topLevel is null || touchPointer is not HeadlessTouchPointer tp || tp.IsEnded) return;
            var target = (tp.Pointer.Captured as Visual) ?? HitTestTarget(topLevel, point) ?? topLevel;
            var args = new PointerEventArgs(InputElement.PointerMovedEvent, target, tp.Pointer, topLevel, point, ++s_timestamp,
                new PointerPointProperties(modifiers | RawInputModifiers.LeftMouseButton, PointerUpdateKind.Other),
                (KeyModifiers)((int)modifiers & 0xF));
            if (target is Interactive interactive)
                interactive.RaiseEvent(args);
        }

        public static void TouchEnd(this TopLevel topLevel, IHeadlessTouchPointer touchPointer, Point point, RawInputModifiers modifiers = RawInputModifiers.None)
        {
            if (topLevel is null || touchPointer is not HeadlessTouchPointer tp || tp.IsEnded) return;
            tp.IsEnded = true;
            var target = (tp.Pointer.Captured as Visual) ?? HitTestTarget(topLevel, point) ?? topLevel;
            var args = new PointerReleasedEventArgs(target, tp.Pointer, topLevel, point, ++s_timestamp,
                new PointerPointProperties(modifiers, PointerUpdateKind.LeftButtonReleased),
                (KeyModifiers)((int)modifiers & 0xF), MouseButton.Left);
            if (target is Interactive interactive)
                interactive.RaiseEvent(args);
            tp.Pointer.Capture(null);
        }

        private sealed class HeadlessTouchPointer(TopLevel topLevel, Pointer pointer) : IHeadlessTouchPointer
        {
            public Pointer Pointer { get; } = pointer;
            public bool IsEnded { get; set; }

            public void Dispose()
            {
                if (IsEnded) return;
                IsEnded = true;
                var captured = Pointer.Captured;
                Pointer.Capture(null);
                if (captured is Interactive interactive)
                {
                    interactive.RaiseEvent(new PointerCaptureLostEventArgs(interactive, Pointer));
                }
                _ = topLevel;
            }
        }

        public static void KeyTextInput(this TopLevel topLevel, string text)
            => FerroBackendHost.HeadlessTextInput(topLevel.FerroHandle, text);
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
