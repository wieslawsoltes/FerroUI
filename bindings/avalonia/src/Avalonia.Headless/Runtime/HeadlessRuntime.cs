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

            if (effective.UseHeadlessDrawing)
                FerroBackendHost.ConfiguredRenderer = FerroRenderingBackend.HeadlessStub;
            else if (FerroBackendHost.ConfiguredRenderer == FerroRenderingBackend.Auto)
                FerroBackendHost.ConfiguredRenderer = FerroRenderingBackend.VelloCpu;

            return builder.UseFerroWindowing(FerroWindowingBackend.Headless, "Headless");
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

    // The session closes the service of the tool tips, which no application has here: FerroUI shows them itself.
    internal interface IToolTipService : IDisposable;
    internal abstract class ToolTipService : IToolTipService
    {
        public abstract void Dispose();
    }
}
