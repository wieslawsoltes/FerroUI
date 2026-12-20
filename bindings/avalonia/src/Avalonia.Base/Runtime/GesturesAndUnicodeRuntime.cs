#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.Threading;
using Avalonia.Input;
using Avalonia.Interactivity;
using FerroUI.Avalonia.Interop;
using FerroAbi = FerroUI.Abi.Avalonia_Base.FerroAbi;

namespace Avalonia.Input
{
    public partial class InputElement
    {
        private GestureRecognizers.GestureRecognizerCollection? _gestureRecognizers { get => _extra?.GestureRecognizers; set => Extra.GestureRecognizers = value; }

        public GestureRecognizers.GestureRecognizerCollection GestureRecognizers
            => _gestureRecognizers ??= new GestureRecognizers.GestureRecognizerCollection(this, RecognizersOfFerro());

        private unsafe ulong RecognizersOfFerro()
        {
            ulong recognizers;
            FerroAbi.Check(FerroAbi.ferro_input_element_gesture_recognizers(FerroHandle, &recognizers));
            return recognizers;
        }
    }
}

namespace Avalonia.Media.TextFormatting.Unicode
{
    public ref partial struct CodepointEnumerator
    {
        private ReadOnlySpan<char> _text;
        public CodepointEnumerator(ReadOnlySpan<char> text) => _text = text;

        public bool MoveNext(out Codepoint codepoint)
        {
            codepoint = default;
            if (_text.IsEmpty) return false;
            codepoint = Codepoint.ReadAt(_text, 0, out int count);
            _text = _text[count..];
            return true;
        }
    }
}

namespace Avalonia.Input.GestureRecognizers
{
    /// <summary>The recognizers are those of FerroUI, with those a control has itself.</summary>
    public unsafe partial class GestureRecognizerCollection
    {
        /// <summary>FerroUI keeps its own part of a recognizer, this the object of .NET.</summary>
        private readonly List<GestureRecognizer> _kept = new();
        private readonly StyledElement? _owner;

        public GestureRecognizerCollection(IInputElement inputElement)
        {
            _owner = inputElement as StyledElement;
            ulong made;
            FerroAbi.Check(FerroAbi.ferro_gesture_recognizer_collection_new(_owner?.FerroHandle ?? 0, &made));
            _ferro = new(made);
        }

        internal GestureRecognizerCollection(StyledElement owner, ulong ferro) : this(ferro) => _owner = owner;

        public void Add(GestureRecognizer recognizer)
        {
            FerroAbi.Check(FerroAbi.ferro_gesture_recognizer_collection_add(FerroHandle, FerroBound.NotNull(recognizer).FerroHandle));
            _kept.Add(recognizer);
            recognizer.SetLogicalParent(_owner);
        }

        public bool Remove(GestureRecognizer recognizer)
        {
            byte removed;
            FerroAbi.Check(FerroAbi.ferro_gesture_recognizer_collection_remove(FerroHandle, recognizer.FerroHandle, &removed));
            if (_kept.Remove(recognizer)) recognizer.SetLogicalParent(null);
            return removed != 0;
        }

        private ulong[] Handles()
        {
            ulong* room = stackalloc ulong[8];
            var handles = new FerroBound.List<ulong>(room, 8);
            int status;
            do status = FerroAbi.ferro_gesture_recognizer_collection_to_vec(FerroHandle, handles.Room, handles.Size, handles.Count); while (handles.Grow(status));
            FerroAbi.Check(status);
            return handles.Take();
        }

        public IEnumerator<GestureRecognizer> GetEnumerator() => ((IEnumerable<GestureRecognizer>)Array.ConvertAll(Handles(), static handle => FerroObjects.Take<GestureRecognizer>(handle)!)).GetEnumerator();
        IEnumerator IEnumerable.GetEnumerator() => GetEnumerator();
    }

    public abstract unsafe partial class GestureRecognizer : IFerroElement
    {
        private static readonly Dictionary<Type, FerroHooks> s_hooks = new();

        protected internal IInputElement? Target
        {
            get
            {
                ulong target;
                FerroAbi.Check(FerroAbi.ferro_gesture_recognizer_target(FerroHandle, &target));
                try { return FerroElementBridge.ElementOf(target) as IInputElement; }
                finally { FerroElementBridge.Release(target); }
            }
        }

        private protected override void OnNativeObjectCreated(ulong handle)
        {
            if (!s_hooks.TryGetValue(GetType(), out var hooks))
                s_hooks[GetType()] = hooks = IsOfApplication((Action<PointerPressedEventArgs>)PointerPressed) || IsOfApplication((Action<PointerEventArgs>)PointerMoved)
                    || IsOfApplication((Action<PointerReleasedEventArgs>)PointerReleased) || IsOfApplication((Action<IPointer>)PointerCaptureLost) ? FerroHooks.Gestures : FerroHooks.None;
            FerroElementBridge.Attach(handle, Weak, hooks);
        }

        protected void Capture(IPointer pointer)
            => FerroNative.Check(FerroImports.RecognizerCapture(FerroHandle, pointer.Id, (int)pointer.Type, pointer.IsPrimary));

        protected abstract void PointerCaptureLost(IPointer pointer);
        protected abstract void PointerMoved(PointerEventArgs e);
        protected abstract void PointerPressed(PointerPressedEventArgs e);
        protected abstract void PointerReleased(PointerReleasedEventArgs e);

        /// <summary><c>base.</c> of an override: the member of the recognizer of FerroUI.</summary>
        private protected void CallBase(RoutedEventArgs e) => FerroNative.Check(FerroImports.RecognizerBase(FerroHandle, e.RoutedEvent!.InputKind, e.Sequence, 0));
        private protected void CallBase(IPointer pointer) => FerroNative.Check(FerroImports.RecognizerBase(FerroHandle, (int)FerroInput.PointerCaptureLost, 0, pointer.Id));

        void IFerroElement.ElementInput(ref FerroInputEvent input)
        {
            if (input.Kind == (int)FerroInput.PointerCaptureLost)
            {
                PointerCaptureLost(InputElement.PointerOf(in input));
                return;
            }
            InputElement.HandleInput(ref input, this, static (recognizer, e) =>
            {
                if (e is PointerPressedEventArgs pressed) recognizer.PointerPressed(pressed);
                else if (e is PointerReleasedEventArgs released) recognizer.PointerReleased(released);
                else recognizer.PointerMoved((PointerEventArgs)e);
            });
        }

        /// <summary>Gives the recognizer an event of the pointer it captured.</summary>
        internal void PointerMovedInternal(PointerEventArgs e) => InputElement.Raise(FerroHandle, e);
        internal void PointerReleasedInternal(PointerReleasedEventArgs e) => InputElement.Raise(FerroHandle, e);
    }
}

namespace Avalonia.Input
{
    public sealed partial class ScrollGestureInertiaStartingEventArgs
    {
        internal ScrollGestureInertiaStartingEventArgs(int id, Vector inertia) : base(InputElement.ScrollGestureInertiaStartingEvent) => (Id, Inertia) = (id, inertia);
    }
}
