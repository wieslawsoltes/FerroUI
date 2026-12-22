#nullable enable
using FerroAbi = FerroUI.Abi.Avalonia_Base.FerroAbi;

namespace Avalonia.Input.GestureRecognizers
{
    /// <summary>The recognizers are those of FerroUI, with those a control has itself.</summary>
    public unsafe partial class GestureRecognizerCollection
    {
        /// <summary>FerroUI keeps its own part of a recognizer, this the object of .NET.</summary>
        private readonly HashSet<GestureRecognizer> _kept = new();

        public void Add(GestureRecognizer recognizer)
        {
            FerroAbi.Check(FerroAbi.ferro_gesture_recognizer_collection_add(FerroHandle, FerroBound.NotNull(recognizer).FerroHandle));
            _kept.Add(recognizer);
        }

        public bool Remove(GestureRecognizer recognizer)
        {
            byte removed;
            FerroAbi.Check(FerroAbi.ferro_gesture_recognizer_collection_remove(FerroHandle, recognizer.FerroHandle, &removed));
            _kept.Remove(recognizer);
            return removed != 0;
        }
    }

    public abstract partial class GestureRecognizer
    {
        protected void Capture(IPointer pointer)
            => FerroNative.Check(FerroImports.RecognizerCapture(FerroHandle, pointer.Id, (int)pointer.Type, pointer.IsPrimary));

        /// <summary><c>base.</c> of an override: the member of the recognizer of FerroUI.</summary>
        private protected void CallBase(RoutedEventArgs e) => FerroNative.Check(FerroImports.RecognizerBase(FerroHandle, e.RoutedEvent!.Number, e.Sequence, 0));
        private protected void CallBase(IPointer pointer) => FerroNative.Check(FerroImports.RecognizerBase(FerroHandle, (int)FerroInput.PointerCaptureLost, 0, pointer.Id));

        internal override void CallInputMember(FerroInput kind, RoutedEventArgs e)
        {
            if (e is PointerPressedEventArgs pressed) PointerPressed(pressed);
            else if (e is PointerReleasedEventArgs released) PointerReleased(released);
            else if (e is PointerCaptureLostEventArgs lost) PointerCaptureLost(lost.Pointer);
            else PointerMoved((PointerEventArgs)e);
        }

        /// <summary>Gives the recognizer an event of the pointer it captured.</summary>
        internal void PointerMovedInternal(PointerEventArgs e) => InputElement.Raise(FerroHandle, e);
        internal void PointerReleasedInternal(PointerReleasedEventArgs e) => InputElement.Raise(FerroHandle, e);
    }
}
