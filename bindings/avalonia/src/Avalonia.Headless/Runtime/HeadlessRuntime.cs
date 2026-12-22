#nullable enable
using System;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Input.Raw;
using Avalonia.Media.Imaging;
using Avalonia.Platform;
using FerroUI.Avalonia.Interop;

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

    // The functions for the tests of an application are those of the original (originals.json), over a window of FerroUI.
    public static partial class HeadlessWindowExtensions
    {
        private static IHeadlessWindow GetImpl(this TopLevel topLevel)
        {
            // The input finds the elements where they are drawn.
            topLevel.UpdateLayout();
            return new FerroHeadlessWindow(topLevel, topLevel.FerroHandle);
        }
    }

    /// <summary>What a person does to a window without a screen (`headless.rs`).</summary>
    internal sealed class FerroHeadlessWindow(TopLevel window, ulong handle) : IHeadlessWindow
    {
        public unsafe WriteableBitmap? GetLastRenderedFrame()
        {
            var pixels = FerroNative.Capture(handle);
            if (pixels.Data == null) return null;
            var dpi = new Vector(96, 96) * window.RenderScaling;
            return new WriteableBitmap(pixels.Format == 2 ? PixelFormats.Rgba8888 : PixelFormats.Bgra8888, AlphaFormat.Unpremul, (nint)pixels.Data, new PixelSize((int)pixels.Width, (int)pixels.Height), dpi, (int)pixels.Stride);
        }

        public void KeyPress(Key key, RawInputModifiers modifiers, PhysicalKey physicalKey, string? keySymbol) => FerroElementBridge.HeadlessKey(handle, true, (int)key, (int)physicalKey, (int)modifiers, keySymbol);
        public void KeyRelease(Key key, RawInputModifiers modifiers, PhysicalKey physicalKey, string? keySymbol) => FerroElementBridge.HeadlessKey(handle, false, (int)key, (int)physicalKey, (int)modifiers, keySymbol);
        public void TextInput(string text) => FerroElementBridge.HeadlessText(handle, text);
        public void MouseDown(Point point, MouseButton button, RawInputModifiers modifiers) => FerroElementBridge.HeadlessMouse(handle, 1, point.X, point.Y, (int)button, (int)modifiers);
        public void MouseMove(Point point, RawInputModifiers modifiers) => FerroElementBridge.HeadlessMouse(handle, 2, point.X, point.Y, 0, (int)modifiers);
        public void MouseUp(Point point, MouseButton button, RawInputModifiers modifiers) => FerroElementBridge.HeadlessMouse(handle, 3, point.X, point.Y, (int)button, (int)modifiers);
        public void MouseWheel(Point point, Vector delta, RawInputModifiers modifiers) => FerroElementBridge.HeadlessWheel(handle, point.X, point.Y, delta.X, delta.Y, (int)modifiers);
        public void Touch(Point point, long touchPointId, RawPointerEventType type, RawInputModifiers modifiers) => FerroElementBridge.HeadlessTouch(handle, type - RawPointerEventType.TouchBegin + 1, (int)touchPointId, point.X, point.Y, (int)modifiers);
        public void SetRenderScaling(double scaling) => FerroElementBridge.SetWindowScaling(handle, scaling);

        public void DragDrop(Point point, RawDragEventType type, IDataTransfer data, DragDropEffects effects, RawInputModifiers modifiers)
        {
            var before = Input.DragDrop.Dragged;
            Input.DragDrop.Dragged = data;
            long native = FerroData.Make(data);
            try { FerroNative.Check(FerroImports.HeadlessDrag(handle, (int)type, point.X, point.Y, native, (int)effects, (int)modifiers)); }
            finally
            {
                FerroImports.DataRelease(native);
                Input.DragDrop.Dragged = before;
            }
        }
    }

    // The session closes the service of the tool tips, which no application has here: FerroUI shows them itself.
    internal interface IToolTipService : IDisposable;
    internal abstract class ToolTipService : IToolTipService
    {
        public abstract void Dispose();
    }
}
