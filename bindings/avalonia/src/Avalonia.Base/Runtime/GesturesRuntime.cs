#nullable enable
using FerroAbi = FerroUI.Abi.Avalonia_Base.FerroAbi;

namespace Avalonia.Input
{
    public partial class InputElement
    {
        public GestureRecognizers.GestureRecognizerCollection GestureRecognizers => Extra.GestureRecognizers ??= new(this, isOwn: true);
    }
}

namespace Avalonia.Input.GestureRecognizers
{
    /// <summary>The recognizers are those of FerroUI, with those a control has itself.</summary>
    public unsafe partial class GestureRecognizerCollection
    {
        /// <summary>FerroUI keeps its own part of a recognizer, this the object of .NET.</summary>
        private readonly HashSet<GestureRecognizer> _kept = new();

        public GestureRecognizerCollection(IInputElement inputElement) : this((InputElement)inputElement, isOwn: false) { }

        /// <summary>The collection of an element, or another one for it.</summary>
        internal GestureRecognizerCollection(InputElement owner, bool isOwn)
        {
            ulong made;
            FerroAbi.Check(isOwn ? FerroAbi.ferro_input_element_gesture_recognizers(owner.FerroHandle, &made) : FerroAbi.ferro_gesture_recognizer_collection_new(owner.FerroHandle, &made));
            _ferro = new(made);
        }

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

        public IEnumerator<GestureRecognizer> GetEnumerator()
        {
            ulong* room = stackalloc ulong[8];
            var handles = new FerroBound.List<ulong>(room, 8);
            int status;
            do status = FerroAbi.ferro_gesture_recognizer_collection_to_vec(FerroHandle, handles.Room, handles.Size, handles.Count); while (handles.Grow(status));
            FerroAbi.Check(status);
            return ((IEnumerable<GestureRecognizer>)Array.ConvertAll(handles.Take(), static handle => FerroObjects.Take<GestureRecognizer>(handle)!)).GetEnumerator();
        }
    }

    public abstract partial class GestureRecognizer
    {
        protected internal unsafe IInputElement? Target
        {
            get
            {
                ulong target;
                FerroAbi.Check(FerroAbi.ferro_gesture_recognizer_target(FerroHandle, &target));
                return FerroObjects.Take<InputElement>(target);
            }
        }

        protected void Capture(IPointer pointer)
            => FerroNative.Check(FerroImports.RecognizerCapture(FerroHandle, pointer.Id, (int)pointer.Type, pointer.IsPrimary));

        /// <summary><c>base.</c> of an override: the member of the recognizer of FerroUI.</summary>
        private protected void CallBase(RoutedEventArgs e) => FerroNative.Check(FerroImports.RecognizerBase(FerroHandle, e.RoutedEvent!.Number, e.Sequence, 0));
        private protected void CallBase(IPointer pointer) => FerroNative.Check(FerroImports.RecognizerBase(FerroHandle, (int)FerroInput.PointerCaptureLost, 0, pointer.Id));

        internal override void CallInputMember(FerroInput kind, RoutedEventArgs e)
        {
            switch (e)
            {
                case PointerPressedEventArgs pressed: PointerPressed(pressed); break;
                case PointerReleasedEventArgs released: PointerReleased(released); break;
                case PointerCaptureLostEventArgs lost: PointerCaptureLost(lost.Pointer); break;
                default: PointerMoved((PointerEventArgs)e); break;
            }
        }

        /// <summary>Gives the recognizer an event of the pointer it captured.</summary>
        internal void PointerMovedInternal(PointerEventArgs e) => InputElement.Raise(FerroHandle, e);
        internal void PointerReleasedInternal(PointerReleasedEventArgs e) => InputElement.Raise(FerroHandle, e);
    }
}
