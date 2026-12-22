// What the original helpers of the mouse and of touch, which are linked, call of the internals of the packages.
using Avalonia.Input;

namespace Avalonia.Input
{
    internal enum CaptureSource { Explicit, Implicit, Platform }

    internal static class PointerCompat
    {
        internal static void CaptureLost(this Pointer pointer, CaptureSource source) => pointer.Capture(null);
    }
}
