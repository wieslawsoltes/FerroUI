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

    public partial class SwipeGestureEventArgs
    {
        private static int s_nextId;

        internal static int GetNextFreeId() => Interlocked.Increment(ref s_nextId);

        public SwipeGestureEventArgs(int id, Vector delta, Vector velocity)
            : base(InputElement.SwipeGestureEvent)
        {
            Id = id;
            Delta = delta;
            Velocity = velocity;
            SwipeDirection = ComputeDirection(delta);
        }

        protected internal SwipeGestureEventArgs()
            : base(InputElement.SwipeGestureEvent) { }

        private static SwipeDirection ComputeDirection(Vector delta)
        {
            if (Math.Abs(delta.X) >= Math.Abs(delta.Y))
                return delta.X >= 0 ? SwipeDirection.Left : SwipeDirection.Right;
            return delta.Y >= 0 ? SwipeDirection.Up : SwipeDirection.Down;
        }
    }

    public partial class SwipeGestureEndedEventArgs
    {
        protected internal SwipeGestureEndedEventArgs()
            : base(InputElement.SwipeGestureEndedEvent) { }

    }
}

namespace Avalonia.Input.GestureRecognizers
{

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
}

namespace Avalonia.Input.GestureRecognizers
{
    public abstract partial class GestureRecognizer
    {
        private IInputElement? _target;

        protected GestureRecognizer() { }

        protected override ulong CreateNativeFerroHandle() => 0;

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

namespace Avalonia.Input.GestureRecognizers
{
    public partial class SwipeGestureRecognizer
    {
        private bool _swiping;
        private Point _trackedRootPoint;
        private IPointer? _tracking;
        private int _id;
        private Vector _velocity;
        private long _lastTimestamp;
        private const double DefaultTapSize = 10;

        public SwipeGestureRecognizer() { }

        protected override void PointerPressed(PointerPressedEventArgs e)
        {
            if (!IsEnabled) return;

            var point = e.GetCurrentPoint(null);
            if ((e.Pointer.Type is PointerType.Touch or PointerType.Pen ||
                 (IsMouseEnabled && e.Pointer.Type == PointerType.Mouse))
                && point.Properties.IsLeftButtonPressed)
            {
                EndGesture();
                _tracking = e.Pointer;
                _id = SwipeGestureEventArgs.GetNextFreeId();
                _trackedRootPoint = point.Position;
                _velocity = default;
                _lastTimestamp = 0;
            }
        }

        protected override void PointerMoved(PointerEventArgs e)
        {
            if (e.Pointer != _tracking) return;

            var rootPoint = e.GetPosition(null);
            var threshold = GetEffectiveThreshold();

            if (!_swiping)
            {
                var horizontalTriggered = CanHorizontallySwipe && Math.Abs(_trackedRootPoint.X - rootPoint.X) > threshold;
                var verticalTriggered = CanVerticallySwipe && Math.Abs(_trackedRootPoint.Y - rootPoint.Y) > threshold;

                if (horizontalTriggered || verticalTriggered)
                {
                    _swiping = true;
                    _trackedRootPoint = new Point(
                        horizontalTriggered
                            ? _trackedRootPoint.X - (_trackedRootPoint.X >= rootPoint.X ? threshold : -threshold)
                            : rootPoint.X,
                        verticalTriggered
                            ? _trackedRootPoint.Y - (_trackedRootPoint.Y >= rootPoint.Y ? threshold : -threshold)
                            : rootPoint.Y);
                    Capture(e.Pointer);
                }
            }

            if (_swiping)
            {
                var delta = _trackedRootPoint - rootPoint;
                var now = Stopwatch.GetTimestamp();
                if (_lastTimestamp > 0)
                {
                    var elapsedSeconds = (double)(now - _lastTimestamp) / Stopwatch.Frequency;
                    if (elapsedSeconds > 0)
                    {
                        var instantVelocity = delta / elapsedSeconds;
                        _velocity = _velocity * 0.5 + instantVelocity * 0.5;
                    }
                }
                _lastTimestamp = now;

                Target?.RaiseEvent(new SwipeGestureEventArgs(_id, delta, _velocity));
                _trackedRootPoint = rootPoint;
                e.Handled = true;
            }
        }

        protected override void PointerCaptureLost(IPointer pointer)
        {
            if (pointer == _tracking)
                EndGesture();
        }

        protected override void PointerReleased(PointerReleasedEventArgs e)
        {
            if (e.Pointer == _tracking && _swiping)
            {
                e.Handled = true;
                EndGesture();
            }
        }

        private void EndGesture()
        {
            _tracking = null;
            if (_swiping)
            {
                _swiping = false;
                var endedArgs = new SwipeGestureEndedEventArgs(_id, _velocity);
                _velocity = default;
                _lastTimestamp = 0;
                _id = 0;
                Target?.RaiseEvent(endedArgs);
            }
        }

        private double GetEffectiveThreshold()
        {
            var configured = Threshold;
            if (configured > 0) return configured;
            var tapSize = AvaloniaLocator.Current?.GetService<IPlatformSettings>()
                ?.GetTapSize(PointerType.Touch).Height ?? DefaultTapSize;
            return tapSize / 2;
        }
    }
}
