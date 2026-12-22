#nullable enable
using System;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Input.Raw;
using Avalonia.Media.Imaging;
using Avalonia.Platform;
using FerroUI.Avalonia.Interop;
using FerroAbi = FerroUI.Abi.Avalonia_Headless.FerroAbi;

namespace Avalonia.Headless
{
    public static partial class AvaloniaHeadlessPlatform
    {
        public static void ForceRenderTimerTick(int count = 1) => FerroNative.Tick(count);
    }

    public static partial class AvaloniaHeadlessPlatformExtensions
    {
        public static AppBuilder UseHeadless(this AppBuilder builder, AvaloniaHeadlessPlatformOptions opts)
        {
            opts ??= new();
            FerroBackendHost.HeadlessFlags = (opts.SupportsWindowPositioning ? 0 : FerroHeadless.Fixed)
                | (opts.UseLogicalDesktopCoordinates ? FerroHeadless.Logical : 0)
                | (opts.OverlayPopups ? 0 : FerroHeadless.Popups)
                | opts.UseSharedMouseDevice switch { null => 0, true => FerroHeadless.OneMouse, _ => FerroHeadless.OwnMouse };
            if (opts.UseHeadlessDrawing) FerroBackendHost.ConfiguredRenderer = FerroRenderingBackend.HeadlessStub;
            else if (FerroBackendHost.ConfiguredRenderer == FerroRenderingBackend.Auto) FerroBackendHost.ConfiguredRenderer = FerroRenderingBackend.VelloCpu;
            return builder.UseFerroWindowing(FerroWindowingBackend.Headless, "Headless");
        }
    }

    // What a person does to a window without a screen is generated: FerroUI runs the jobs and renders before and after it.
    public static partial class HeadlessWindowExtensions
    {
        public static WriteableBitmap? CaptureRenderedFrame(this TopLevel topLevel) => GetLastRenderedFrame(topLevel);

        public static unsafe WriteableBitmap? GetLastRenderedFrame(this TopLevel topLevel)
        {
            if (FerroBackendHost.ActiveRenderer == FerroRenderingBackend.HeadlessStub)
                throw new NotSupportedException("To capture a rendered frame, make sure that headless application was initialized with '.UseSkia()' and disabled 'UseHeadlessDrawing' in the 'AvaloniaHeadlessPlatformOptions'.");
            var pixels = FerroNative.Capture(topLevel.FerroHandle);
            if (pixels.Data == null) return null;
            var dpi = new Vector(96, 96) * topLevel.RenderScaling;
            return new WriteableBitmap(pixels.Format == 2 ? PixelFormats.Rgba8888 : PixelFormats.Bgra8888, AlphaFormat.Unpremul, (nint)pixels.Data, new PixelSize((int)pixels.Width, (int)pixels.Height), dpi, (int)pixels.Stride);
        }

        public static void DragDrop(this TopLevel topLevel, Point point, RawDragEventType type, IDataTransfer data, DragDropEffects effects, RawInputModifiers modifiers = RawInputModifiers.None)
        {
            var before = Input.DragDrop.Dragged;
            Input.DragDrop.Dragged = data;
            long native = FerroData.Make(data);
            try { FerroNative.Check(FerroImports.HeadlessDrag(topLevel.FerroHandle, (int)type, point.X, point.Y, native, (int)effects, (int)modifiers)); }
            finally
            {
                FerroImports.DataRelease(native);
                Input.DragDrop.Dragged = before;
            }
        }
    }

    /// <summary>A touch FerroUI has.</summary>
    internal sealed class FerroTouchPointer(ulong handle) : IHeadlessTouchPointer
    {
        private readonly FerroOwned _ferro = new(handle);
        internal static ulong HandleOf(IHeadlessTouchPointer pointer) => pointer is FerroTouchPointer own ? own._ferro.Handle : throw new ArgumentException("The touch pointer was not created by TouchBegin.", "touchPointer");
        public void Dispose() => FerroAbi.Check(FerroAbi.ferro_i_disposable_dispose(_ferro.Handle));
    }

    // The session closes the service of the tool tips, which no application has here: FerroUI shows them itself.
    internal interface IToolTipService : IDisposable;
    internal abstract class ToolTipService : IToolTipService
    {
        public abstract void Dispose();
    }
}
