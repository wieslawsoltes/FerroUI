#nullable enable
using System;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Media.Imaging;
using Avalonia.Platform;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Headless
{
    public static partial class AvaloniaHeadlessPlatform
    {
        public static void ForceRenderTimerTick(int count = 1) => FerroBackendHost.HeadlessTick(count);
    }

    public static partial class AvaloniaHeadlessPlatformExtensions
    {
        public static AppBuilder UseHeadless(this AppBuilder builder, AvaloniaHeadlessPlatformOptions opts)
        {
            FerroBackendHost.ConfiguredWindowing = FerroWindowingBackend.Headless;
            if (opts != null && opts.UseHeadlessDrawing)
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
                // Zero-copy WriteableBitmap directly wrapping FerroUI's shared-memory framebuffer pointer!
                return new WriteableBitmap(
                    PixelFormats.Bgra8888,
                    AlphaFormat.Unpremul,
                    (nint)fb.Data,
                    new PixelSize((int)fb.Width, (int)fb.Height),
                    new Vector(96.0, 96.0),
                    (int)fb.Stride);
            }
            return null;
        }

        public static WriteableBitmap? GetLastRenderedFrame(this TopLevel topLevel) => CaptureRenderedFrame(topLevel);

        public static void MouseDown(this TopLevel topLevel, Point point, MouseButton button, RawInputModifiers modifiers = RawInputModifiers.None)
            => FerroBackendHost.HeadlessMouse(topLevel.FerroHandle, kind: 1, point.X, point.Y, (int)button, (uint)modifiers);

        public static void MouseMove(this TopLevel topLevel, Point point, RawInputModifiers modifiers = RawInputModifiers.None)
            => FerroBackendHost.HeadlessMouse(topLevel.FerroHandle, kind: 2, point.X, point.Y, 0, (uint)modifiers);

        public static void MouseUp(this TopLevel topLevel, Point point, MouseButton button, RawInputModifiers modifiers = RawInputModifiers.None)
            => FerroBackendHost.HeadlessMouse(topLevel.FerroHandle, kind: 3, point.X, point.Y, (int)button, (uint)modifiers);

        public static void KeyTextInput(this TopLevel topLevel, string text)
            => FerroBackendHost.HeadlessTextInput(topLevel.FerroHandle, text);
    }
}
