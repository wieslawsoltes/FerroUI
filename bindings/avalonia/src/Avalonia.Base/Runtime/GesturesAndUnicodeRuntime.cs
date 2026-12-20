#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.Threading;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Platform;

namespace Avalonia.Input
{
    public partial class InputElement
    {
        private GestureRecognizers.GestureRecognizerCollection? _gestureRecognizers { get => _extra?.GestureRecognizers; set => Extra.GestureRecognizers = value; }

        public GestureRecognizers.GestureRecognizerCollection GestureRecognizers
            => _gestureRecognizers ??= new GestureRecognizers.GestureRecognizerCollection(this);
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
    public partial class GestureRecognizerCollection
    {
        private readonly IInputElement? _inputElement;
        private readonly List<GestureRecognizer> _recognizers = new();
        private bool _hooked;

        public GestureRecognizerCollection(IInputElement inputElement)
        {
            _inputElement = inputElement ?? throw new ArgumentNullException(nameof(inputElement));
        }

        protected internal GestureRecognizerCollection() { }

        public int Count => _recognizers.Count;

        private void EnsureHooked()
        {
            if (_hooked || _inputElement is not Interactive interactive) return;
            _hooked = true;
            interactive.AddHandler(InputElement.PointerPressedEvent, OnPointerPressed, RoutingStrategies.Direct | RoutingStrategies.Bubble, handledEventsToo: true);
            interactive.AddHandler(InputElement.PointerMovedEvent, OnPointerMoved, RoutingStrategies.Direct | RoutingStrategies.Bubble, handledEventsToo: true);
            interactive.AddHandler(InputElement.PointerReleasedEvent, OnPointerReleased, RoutingStrategies.Direct | RoutingStrategies.Bubble, handledEventsToo: true);
            interactive.AddHandler(InputElement.PointerCaptureLostEvent, OnPointerCaptureLost, RoutingStrategies.Direct | RoutingStrategies.Bubble, handledEventsToo: true);
        }

        private void OnPointerPressed(object? sender, PointerPressedEventArgs e)
        {
            if (e.Pointer is Pointer p && p.IsGestureRecognitionSkipped) return;
            for (int i = 0; i < _recognizers.Count; i++)
                _recognizers[i].OnPointerPressedInternal(e);
        }

        private void OnPointerMoved(object? sender, PointerEventArgs e)
        {
            if (e.Pointer is Pointer p && p.IsGestureRecognitionSkipped) return;
            for (int i = 0; i < _recognizers.Count; i++)
                _recognizers[i].OnPointerMovedInternal(e);
        }

        private void OnPointerReleased(object? sender, PointerReleasedEventArgs e)
        {
            if (e.Pointer is Pointer p && p.IsGestureRecognitionSkipped) return;
            for (int i = 0; i < _recognizers.Count; i++)
                _recognizers[i].OnPointerReleasedInternal(e);
        }

        private void OnPointerCaptureLost(object? sender, PointerCaptureLostEventArgs e)
        {
            for (int i = 0; i < _recognizers.Count; i++)
                _recognizers[i].OnPointerCaptureLostInternal(e.Pointer);
        }

        public void Add(GestureRecognizer recognizer)
        {
            if (recognizer is null) throw new ArgumentNullException(nameof(recognizer));
            EnsureHooked();
            recognizer.Target = _inputElement;
            _recognizers.Add(recognizer);
        }

        public bool Remove(GestureRecognizer recognizer)
        {
            if (recognizer is null) return false;
            if (_recognizers.Remove(recognizer))
            {
                recognizer.Target = null;
                return true;
            }
            return false;
        }

        public IEnumerator<GestureRecognizer> GetEnumerator() => _recognizers.GetEnumerator();
        IEnumerator IEnumerable.GetEnumerator() => _recognizers.GetEnumerator();
    }

    public abstract partial class GestureRecognizer
    {
        private IInputElement? _target;

        protected GestureRecognizer() { }

        protected internal IInputElement? Target
        {
            get => _target;
            internal set => _target = value;
        }

        protected void Capture(IPointer pointer)
        {
            if (pointer != null && _target != null)
                pointer.Capture(_target);
        }

        protected abstract void PointerCaptureLost(IPointer pointer);
        protected abstract void PointerMoved(PointerEventArgs e);
        protected abstract void PointerPressed(PointerPressedEventArgs e);
        protected abstract void PointerReleased(PointerReleasedEventArgs e);

        internal void OnPointerPressedInternal(PointerPressedEventArgs e) => PointerPressed(e);
        internal void OnPointerMovedInternal(PointerEventArgs e) => PointerMoved(e);
        internal void OnPointerReleasedInternal(PointerReleasedEventArgs e) => PointerReleased(e);
        internal void OnPointerCaptureLostInternal(IPointer pointer) => PointerCaptureLost(pointer);
    }

}
