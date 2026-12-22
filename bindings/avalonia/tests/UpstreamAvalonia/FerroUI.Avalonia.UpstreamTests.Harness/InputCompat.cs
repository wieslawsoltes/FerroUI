// What the original helpers of the mouse and of touch, which are linked, call of the internals of the packages.
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Input.TextInput;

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
    }

    internal enum CaptureSource { Explicit, Implicit, Platform }

    internal static class PointerCompat
    {
        internal static void CaptureLost(this Pointer pointer, CaptureSource source) => pointer.Capture(null);
    }
}
