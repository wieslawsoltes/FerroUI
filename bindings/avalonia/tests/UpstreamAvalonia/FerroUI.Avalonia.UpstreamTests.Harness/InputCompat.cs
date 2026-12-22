// What the original helpers of the mouse and of touch, which are linked, call of the internals of the packages.
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Input.GestureRecognizers;
using Avalonia.Input.TextInput;
using Avalonia.Rendering;
using FerroUI.Avalonia.Interop;
using FerroAbi = FerroUI.Abi.Avalonia_Controls.FerroAbi;

namespace Avalonia.Input
{
    /// <summary>The root of the input of a window, which FerroUI has: .NET gives it only the element.</summary>
    internal sealed class WindowInputRoot(TopLevel window) : IInputRoot
    {
        public IInputElement? CursorElement { get; set; }
        public IFocusManager? FocusManager => window.FocusManager;
        public InputElement FocusRoot => window;
        public ITextInputMethodImpl? InputMethod => null;
        public InputElement? RootElement => window;
        public IInputElement? PointerOverElement { get; set; }
        public void PointerOverInvalidated() { }
    }

    public static class InputRootCompat
    {
        public static IInputRoot? GetInputRoot(this Visual visual) => TopLevel.GetTopLevel(visual) is { } window ? new WindowInputRoot(window) : null;

        extension(TopLevel window)
        {
            internal IInputRoot InputRoot => new WindowInputRoot(window);

            /// <summary>FerroUI finds what is at a place: the tests give a tester only for elements that are there.</summary>
            internal IHitTester HitTesterOverride { set { } }
        }
    }

    /// <summary>What the helpers give the recognizer that captured their pointer.</summary>
    internal static class GestureCompat
    {
        internal static void PointerMovedInternal(this GestureRecognizer recognizer, PointerEventArgs e) => InputElement.Raise(recognizer.FerroHandle, e);
        internal static void PointerReleasedInternal(this GestureRecognizer recognizer, PointerReleasedEventArgs e) => InputElement.Raise(recognizer.FerroHandle, e);
    }

    internal enum CaptureSource { Explicit, Implicit, Platform }

    internal static class PointerCompat
    {
        internal static void CaptureLost(this Pointer pointer, CaptureSource source) => pointer.Capture(null);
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
}

namespace Avalonia.Controls
{
    /// <summary>What shows a window in the original package. FerroUI has one, which has no object in .NET.</summary>
    internal abstract class PresentationSource
    {
        internal abstract global::Avalonia.Platform.ITopLevelImpl? PlatformImpl { get; }
    }
}
