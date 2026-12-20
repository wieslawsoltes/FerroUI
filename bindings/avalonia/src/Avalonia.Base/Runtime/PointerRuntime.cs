#nullable enable
using System;
using System.Collections.Generic;
using System.Threading;
using Avalonia.Input.Raw;
using Avalonia.Interactivity;

namespace Avalonia.Input
{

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

        public PointerPointProperties Properties { get; }

        public PointerPoint GetCurrentPoint(Visual? relativeTo)
            => new(Pointer, GetPosition(relativeTo), Properties);

        public IReadOnlyList<PointerPoint> GetIntermediatePoints(Visual? relativeTo)
            => new[] { GetCurrentPoint(relativeTo) };
    }

    public partial class ContextRequestedEventArgs
    {
        private readonly PointerEventArgs? _pointerEventArgs;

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
        protected internal PlatformHandle() { }

        public override string ToString() => $"{HandleDescriptor}: 0x{Handle:X}";
        public static bool operator ==(PlatformHandle? left, PlatformHandle? right) => Equals(left, right);
        public static bool operator !=(PlatformHandle? left, PlatformHandle? right) => !Equals(left, right);
    }
}
