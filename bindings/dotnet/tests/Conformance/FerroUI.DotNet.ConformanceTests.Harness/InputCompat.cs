// What the original helpers of the mouse and of touch, which are linked, and the tests of input call of the internals of the packages.
using System;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Input.GestureRecognizers;
using Avalonia.Input.Raw;
using Avalonia.Interactivity;
using Avalonia.Rendering;
using Avalonia.VisualTree;
using FerroUI.Avalonia.Interop;
using FerroAbi = FerroUI.Abi.Avalonia_Controls.FerroAbi;

namespace Avalonia.Input
{
    /// <summary>Gives the raw events of a test to their devices, as those of a platform.</summary>
    public sealed class InputManager : IInputManager
    {
        public static IInputManager? Instance { get; } = new InputManager();
        public IObservable<RawInputEventArgs> PreProcess => throw new NotSupportedException();
        public IObservable<RawInputEventArgs> Process => throw new NotSupportedException();
        public IObservable<RawInputEventArgs> PostProcess => throw new NotSupportedException();
        public void ProcessInput(RawInputEventArgs e) => e.Device?.ProcessRawEvent(e);
    }

    public static unsafe class InputRootCompat
    {
        public static IInputRoot? GetInputRoot(this Visual visual) => visual.PresentationSource?.InputRoot;

        extension(TopLevel window)
        {
            internal IInputRoot InputRoot => window.PresentationSource;

            /// <summary>The element FerroUI has around a window, which has no class in .NET.</summary>
            internal InputElement TopLevelHost => (InputElement)AvaloniaObject.At(FerroTrees.VisualParent(window.NativeAddress))!;

            /// <summary>FerroUI asks the tester of a test what is at a place of the window.</summary>
            internal IHitTester HitTesterOverride
            {
                set => FerroNative.Check(FerroImports.TopLevelHitTester(window.FerroHandle, &FirstAt, (void*)GCHandle.ToIntPtr(GCHandle.Alloc(new Tester(value, new(window))))));
            }
        }

        extension(PresentationSource source)
        {
            internal global::Avalonia.Platform.ITopLevelImpl? PlatformImpl => (source.RootVisual as TopLevel)?.PlatformImpl;
            internal void Dispose() => (source.RootVisual as Window)?.Close();
        }

        private sealed record Tester(IHitTester Given, WeakReference<TopLevel> Window);

        /// <summary>The element around a window has no object, for which the tests have the window.</summary>
        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static ulong FirstAt(void* state, double x, double y, void* within)
        {
            try
            {
                var tester = (Tester)GCHandle.FromIntPtr((nint)state).Target!;
                if (FerroElementBridge.ElementOfData((nint)within) is not Visual visual)
                {
                    if (!tester.Window.TryGetTarget(out var window)) return 0;
                    visual = window;
                }
                static bool All(Visual _) => true;
                var found = tester.Given.HitTestFirst(new Point(x, y), visual, All) ?? tester.Given.HitTest(new Point(x, y), visual, All)?.FirstOrDefault();
                return found?.FerroHandle ?? 0;
            }
            catch (Exception e)
            {
                FerroElementBridge.Failed(e);
                return 0;
            }
        }
    }

    /// <summary>What the helpers give the recognizer that captured their pointer.</summary>
    internal static class GestureCompat
    {
        internal static void PointerMovedInternal(this GestureRecognizer recognizer, PointerEventArgs e) => InputElement.Raise(recognizer.FerroHandle, e);
        internal static void PointerReleasedInternal(this GestureRecognizer recognizer, PointerReleasedEventArgs e) => InputElement.Raise(recognizer.FerroHandle, e);
    }

    /// <summary>The event of an access key, as the handler of upstream raises it on the elements that have the key.</summary>
    internal sealed class AccessKeyEventArgs(string key, bool isMultiple) : RoutedEventArgs(InputElement.AccessKey)
    {
        public string Key => key;
        public bool IsMultiple => isMultiple;
    }

    internal static class PointerCompat
    {
        internal static void CaptureLost(this Pointer pointer, CaptureSource source) => pointer.Capture(null, source);
    }
}

namespace Avalonia.Controls.Primitives
{
    /// <summary>The layer that closes a popup by a press beside it: .NET has no class for it.</summary>
    internal static class LightDismissOverlayLayer
    {
        internal static unsafe Control? GetLightDismissOverlayLayer(Visual visual)
        {
            ulong layer;
            FerroAbi.Check(FerroAbi.ferro_light_dismiss_overlay_layer_get_light_dismiss_overlay_layer(visual.FerroHandle, &layer));
            return FerroObjects.Take<Control>(layer);
        }
    }

    /// <summary>The layer popups are in that have no window: .NET has no class for it.</summary>
    internal static class PopupOverlayLayer
    {
        internal static unsafe Control? GetPopupOverlayLayer(Visual visual)
        {
            ulong layer;
            FerroAbi.Check(FerroAbi.ferro_popup_overlay_layer_get_popup_overlay_layer(visual.FerroHandle, &layer));
            return FerroObjects.Take<Control>(layer);
        }
    }

    internal static class PopupCompat
    {
        /// <summary>What shows an open tool tip.</summary>
        extension(ToolTip tip) { public Control? PopupHost => HostOf(tip); }

        /// <summary>What shows an open popup.</summary>
        extension(Popup popup) { public Control? Host => popup is { IsOpen: true, Child: { } child } ? HostOf(child) : null; }

        private static Control? HostOf(Visual shown) => (Control?)shown.FindAncestorOfType<OverlayPopupHost>() ?? TopLevel.GetTopLevel(shown) as PopupRoot;
    }
}
