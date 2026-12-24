#nullable enable
using System;
using System.Collections.Generic;
using System.Threading;
using Avalonia.Input.Raw;
using Avalonia.Interactivity;

namespace Avalonia.Input
{
    public partial class Pointer
    {
        private static int s_nextFreePointerId = 1000;
        private IInputElement? _captured;

        public Pointer(int id, PointerType type, bool isPrimary)
        {
            Id = id;
            Type = type;
            IsPrimary = isPrimary;
        }

        protected internal Pointer() { }

        public IInputElement? Captured => _captured;
        public int Id { get; }
        public bool IsGestureRecognitionSkipped { get; set; }
        public bool IsPrimary { get; }
        public PointerType Type { get; }

        public static int GetNextFreeId() => Interlocked.Increment(ref s_nextFreePointerId);

        public void Capture(IInputElement? control)
        {
            if (ReferenceEquals(_captured, control)) return;
            var old = _captured;
            _captured = control;
            PlatformCapture(control);
            if (old is Interactive oldInteractive && control != null)
            {
                oldInteractive.RaiseEvent(new PointerCaptureLostEventArgs(oldInteractive, this));
            }
        }

        protected virtual void PlatformCapture(IInputElement? element) { }

        public void Dispose()
        {
            _captured = null;
        }
    }

    public partial class PointerCaptureLostEventArgs
    {
        public PointerCaptureLostEventArgs(object source, IPointer pointer)
            : base(InputElement.PointerCaptureLostEvent, source)
        {
            Pointer = pointer;
        }

        protected internal PointerCaptureLostEventArgs()
            : base(InputElement.PointerCaptureLostEvent) { }

        public IPointer Pointer { get; } = null!;
    }

    public partial struct PointerPointProperties
    {
        public static PointerPointProperties None => default;

        public PointerPointProperties() { }

        public PointerPointProperties(RawInputModifiers modifiers, PointerUpdateKind kind)
            : this(modifiers, kind, 0f, 0.5f, 0f, 0f, default) { }

        public PointerPointProperties(RawInputModifiers modifiers, PointerUpdateKind kind, float twist, float pressure, float xTilt, float yTilt)
            : this(modifiers, kind, twist, pressure, xTilt, yTilt, default) { }

        public PointerPointProperties(RawInputModifiers modifiers, PointerUpdateKind kind, float twist, float pressure, float xTilt, float yTilt, Rect contactRect)
        {
            IsLeftButtonPressed = (modifiers & RawInputModifiers.LeftMouseButton) != 0;
            IsMiddleButtonPressed = (modifiers & RawInputModifiers.MiddleMouseButton) != 0;
            IsRightButtonPressed = (modifiers & RawInputModifiers.RightMouseButton) != 0;
            IsXButton1Pressed = (modifiers & RawInputModifiers.XButton1MouseButton) != 0;
            IsXButton2Pressed = (modifiers & RawInputModifiers.XButton2MouseButton) != 0;
            IsBarrelButtonPressed = (modifiers & RawInputModifiers.PenBarrelButton) != 0;
            IsInverted = (modifiers & RawInputModifiers.PenInverted) != 0;
            IsEraser = (modifiers & RawInputModifiers.PenEraser) != 0;
            PointerUpdateKind = kind;
            Twist = twist;
            Pressure = pressure;
            XTilt = xTilt;
            YTilt = yTilt;
            ContactRect = contactRect;
        }

        public Rect ContactRect { get; }
        public bool IsBarrelButtonPressed { get; }
        public bool IsEraser { get; }
        public bool IsInverted { get; }
        public bool IsLeftButtonPressed { get; }
        public bool IsMiddleButtonPressed { get; }
        public bool IsRightButtonPressed { get; }
        public bool IsXButton1Pressed { get; }
        public bool IsXButton2Pressed { get; }
        public PointerUpdateKind PointerUpdateKind { get; }
        public float Pressure { get; }
        public float Twist { get; }
        public float XTilt { get; }
        public float YTilt { get; }

        public bool Equals(PointerPointProperties other) =>
            IsLeftButtonPressed == other.IsLeftButtonPressed &&
            IsMiddleButtonPressed == other.IsMiddleButtonPressed &&
            IsRightButtonPressed == other.IsRightButtonPressed &&
            IsXButton1Pressed == other.IsXButton1Pressed &&
            IsXButton2Pressed == other.IsXButton2Pressed &&
            IsBarrelButtonPressed == other.IsBarrelButtonPressed &&
            IsInverted == other.IsInverted &&
            IsEraser == other.IsEraser &&
            PointerUpdateKind == other.PointerUpdateKind &&
            Pressure.Equals(other.Pressure) &&
            Twist.Equals(other.Twist) &&
            XTilt.Equals(other.XTilt) &&
            YTilt.Equals(other.YTilt) &&
            ContactRect.Equals(other.ContactRect);

        public override bool Equals(object? obj) => obj is PointerPointProperties p && Equals(p);
        public override int GetHashCode() => HashCode.Combine(IsLeftButtonPressed, IsMiddleButtonPressed, IsRightButtonPressed, PointerUpdateKind, Pressure, ContactRect);
        public override string ToString() => $"PointerPointProperties({PointerUpdateKind})";
        public static bool operator ==(PointerPointProperties left, PointerPointProperties right) => left.Equals(right);
        public static bool operator !=(PointerPointProperties left, PointerPointProperties right) => !left.Equals(right);
    }

    public partial struct PointerPoint
    {
        public PointerPoint(IPointer pointer, Point position, PointerPointProperties properties)
        {
            Pointer = pointer;
            Position = position;
            Properties = properties;
        }

        public IPointer Pointer { get; }
        public Point Position { get; }
        public PointerPointProperties Properties { get; }

        public bool Equals(PointerPoint other) =>
            Equals(Pointer, other.Pointer) && Position.Equals(other.Position) && Properties.Equals(other.Properties);
        public override bool Equals(object? obj) => obj is PointerPoint other && Equals(other);
        public override int GetHashCode() => HashCode.Combine(Pointer, Position, Properties);
        public override string ToString() => $"{Position}";
        public static bool operator ==(PointerPoint left, PointerPoint right) => left.Equals(right);
        public static bool operator !=(PointerPoint left, PointerPoint right) => !left.Equals(right);
    }

    public partial class PointerEventArgs
    {
        private readonly Visual? _rootVisual;
        private readonly Point _rootVisualPosition;
        private readonly Lazy<IReadOnlyList<RawPointerPoint>>? _previousPoints;

        public PointerEventArgs(
            RoutedEvent routedEvent,
            object? source,
            IPointer pointer,
            Visual? rootVisual,
            Point rootVisualPosition,
            ulong timestamp,
            PointerPointProperties properties,
            KeyModifiers modifiers)
            : this(routedEvent, source, pointer, rootVisual, rootVisualPosition, timestamp, properties, modifiers, null, null) { }

        public PointerEventArgs(
            RoutedEvent routedEvent,
            object? source,
            IPointer pointer,
            Visual? rootVisual,
            Point rootVisualPosition,
            ulong timestamp,
            PointerPointProperties properties,
            KeyModifiers modifiers,
            Lazy<IReadOnlyList<RawPointerPoint>>? previousPoints,
            object? platformInputEventCookie = null)
            : base(routedEvent, source)
        {
            Pointer = pointer;
            _rootVisual = rootVisual;
            _rootVisualPosition = rootVisualPosition;
            Timestamp = timestamp;
            Properties = properties;
            KeyModifiers = modifiers;
            _previousPoints = previousPoints;
            PlatformInputEventCookie = platformInputEventCookie;
        }

        protected internal PointerEventArgs() { }

        public KeyModifiers KeyModifiers { get; }
        public object? PlatformInputEventCookie { get; }
        public IPointer Pointer { get; } = null!;
        public PointerPointProperties Properties { get; }
        public ulong Timestamp { get; }

        public Point GetPosition(Visual? relativeTo)
        {
            if (_rootVisual is null) return _rootVisualPosition;
            if (relativeTo is null || ReferenceEquals(relativeTo, _rootVisual)) return _rootVisualPosition;
            return _rootVisual.TranslatePoint(_rootVisualPosition, relativeTo) ?? _rootVisualPosition;
        }

        public PointerPoint GetCurrentPoint(Visual? relativeTo)
            => new(Pointer, GetPosition(relativeTo), Properties);

        public IReadOnlyList<PointerPoint> GetIntermediatePoints(Visual? relativeTo)
            => new[] { GetCurrentPoint(relativeTo) };

        public void PreventGestureRecognition()
        {
            if (Pointer is Pointer p) p.IsGestureRecognitionSkipped = true;
        }
    }

    public partial class PointerDeltaEventArgs
    {
        public PointerDeltaEventArgs(
            RoutedEvent routedEvent,
            object? source,
            IPointer pointer,
            Visual? rootVisual,
            Point rootVisualPosition,
            ulong timestamp,
            PointerPointProperties properties,
            KeyModifiers modifiers,
            Vector delta)
            : base(routedEvent, source, pointer, rootVisual, rootVisualPosition, timestamp, properties, modifiers)
        {
            Delta = delta;
        }

        protected internal PointerDeltaEventArgs() { }

        public Vector Delta { get; }
    }

    public partial class PointerPressedEventArgs
    {
        public PointerPressedEventArgs(
            object? source,
            IPointer pointer,
            Visual? rootVisual,
            Point rootVisualPosition,
            ulong timestamp,
            PointerPointProperties properties,
            KeyModifiers modifiers,
            int clickCount = 1)
            : this(source, pointer, rootVisual, rootVisualPosition, timestamp, properties, modifiers, clickCount, null) { }

        public PointerPressedEventArgs(
            object? source,
            IPointer pointer,
            Visual? rootVisual,
            Point rootVisualPosition,
            ulong timestamp,
            PointerPointProperties properties,
            KeyModifiers modifiers,
            int clickCount,
            object? platformInputEventCookie)
            : base(InputElement.PointerPressedEvent, source, pointer, rootVisual, rootVisualPosition, timestamp, properties, modifiers, null, platformInputEventCookie)
        {
            ClickCount = clickCount;
        }

        protected internal PointerPressedEventArgs()
            : base(InputElement.PointerPressedEvent, null, null!, null, default, 0, default, default) { }

        public int ClickCount { get; }
    }

    public partial class PointerReleasedEventArgs
    {
        public PointerReleasedEventArgs(
            object? source,
            IPointer pointer,
            Visual? rootVisual,
            Point rootVisualPosition,
            ulong timestamp,
            PointerPointProperties properties,
            KeyModifiers modifiers,
            MouseButton initialPressMouseButton)
            : base(InputElement.PointerReleasedEvent, source, pointer, rootVisual, rootVisualPosition, timestamp, properties, modifiers)
        {
            InitialPressMouseButton = initialPressMouseButton;
        }

        protected internal PointerReleasedEventArgs()
            : base(InputElement.PointerReleasedEvent, null, null!, null, default, 0, default, default) { }

        public MouseButton InitialPressMouseButton { get; }
    }

    public partial class ContextRequestedEventArgs
    {
        private readonly PointerEventArgs? _pointerEventArgs;

        public ContextRequestedEventArgs()
            : base(InputElement.ContextRequestedEvent)
        {
        }

        public ContextRequestedEventArgs(PointerEventArgs pointerEventArgs)
            : base(InputElement.ContextRequestedEvent)
        {
            _pointerEventArgs = pointerEventArgs;
        }

        public ContextRequestedEventArgs(ContextRequestedEventArgs contextRequestedEventArgs)
            : base(InputElement.ContextRequestedEvent)
        {
            _pointerEventArgs = contextRequestedEventArgs?._pointerEventArgs;
        }

        internal PointerType? PointerType => _pointerEventArgs?.Pointer?.Type;

        public bool TryGetPosition(InputElement? relativeTo, out Point point)
        {
            if (_pointerEventArgs != null)
            {
                point = _pointerEventArgs.GetPosition(relativeTo);
                return true;
            }
            point = default;
            return false;
        }
    }
}

namespace Avalonia.Platform
{
    public partial class PlatformHandle
    {
        public PlatformHandle(nint handle, string? descriptor)
        {
            Handle = handle;
            HandleDescriptor = descriptor!;
        }

        protected internal PlatformHandle() { }

        public nint Handle { get; }
        public string HandleDescriptor { get; } = string.Empty;

        public bool Equals(PlatformHandle? other)
            => other is not null && Handle == other.Handle && string.Equals(HandleDescriptor, other.HandleDescriptor, StringComparison.Ordinal);

        public override bool Equals(object? obj) => obj is PlatformHandle other && Equals(other);
        public override int GetHashCode() => HashCode.Combine(Handle, HandleDescriptor);
        public override string ToString() => $"{HandleDescriptor}: 0x{Handle:X}";
        public static bool operator ==(PlatformHandle? left, PlatformHandle? right) => Equals(left, right);
        public static bool operator !=(PlatformHandle? left, PlatformHandle? right) => !Equals(left, right);
    }
}
