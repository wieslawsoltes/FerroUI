#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Text;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using Avalonia.Collections;
using Avalonia.Media.Immutable;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Media
{
    /// <summary>The icon of a window, which is a bitmap.</summary>
    internal interface INativeIcon { Bitmap Bitmap { get; } }

    /// <summary>What FerroUI draws with: the object it has for a brush, a pen, an image or an effect of .NET.</summary>
    internal static class NativeMedia
    {
        private static readonly ConditionalWeakTable<object, AvaloniaObject> s_twins = new();

        /// <summary>The handle of the object of FerroUI for a value, zero for none. A value that is no object of the property
        /// system, as an immutable brush, has one made of its values, which stays as long as the value does.</summary>
        internal static ulong HandleOf(object? value) => value switch
        {
            null => 0,
            AvaloniaObject known => known.Counterpart,
            Bitmap bitmap => bitmap.FerroHandle,
            BoxShadows shadows => shadows.FerroHandle,
            Transformation.TransformOperations operations => operations.FerroHandle,
            IBrush or IPen or IDashStyle or IEffect or ITransform => TwinOf(value)?.FerroHandle ?? 0,
            _ => 0,
        };

        private static AvaloniaObject? TwinOf(object value)
        {
            if (s_twins.TryGetValue(value, out var known)) return known;
            var made = Make(value);
            if (made != null) s_twins.AddOrUpdate(value, made);
            return made;
        }

        private static AvaloniaObject? Make(object value)
        {
            switch (value)
            {
                case ISolidColorBrush solid: return With(new SolidColorBrush(solid.Color), solid);
                case ILinearGradientBrush linear:
                    return Stops(new LinearGradientBrush { StartPoint = linear.StartPoint, EndPoint = linear.EndPoint }, linear);
                case IRadialGradientBrush radial:
                    return Stops(new RadialGradientBrush { Center = radial.Center, GradientOrigin = radial.GradientOrigin, RadiusX = radial.RadiusX, RadiusY = radial.RadiusY }, radial);
                case IConicGradientBrush conic: return Stops(new ConicGradientBrush { Angle = conic.Angle, Center = conic.Center }, conic);
                case IImageBrush image:
                    return With(new ImageBrush
                    {
                        Source = image.Source, AlignmentX = image.AlignmentX, AlignmentY = image.AlignmentY, DestinationRect = image.DestinationRect,
                        SourceRect = image.SourceRect, Stretch = image.Stretch, TileMode = image.TileMode,
                    }, image);
                case IPen pen: return new Pen(pen.Brush, pen.Thickness, pen.DashStyle, pen.LineCap, pen.LineJoin, pen.MiterLimit);
                case IDashStyle dash: return new DashStyle { Dashes = new(dash.Dashes ?? Array.Empty<double>()), Offset = dash.Offset };
                case IBlurEffect blur: return new BlurEffect { Radius = blur.Radius };
                case IDropShadowEffect shadow:
                    return new DropShadowEffect { OffsetX = shadow.OffsetX, OffsetY = shadow.OffsetY, BlurRadius = shadow.BlurRadius, Color = shadow.Color, Opacity = shadow.Opacity };
                case ITransform transform: return new MatrixTransform(transform.Value);
                default: return null;
            }
        }

        private static Brush With(Brush brush, IBrush source)
        {
            brush.Opacity = source.Opacity;
            if (source.Transform != null) (brush.Transform, brush.TransformOrigin) = (source.Transform, source.TransformOrigin);
            return brush;
        }

        private static Brush Stops(GradientBrush brush, IGradientBrush source)
        {
            brush.SpreadMethod = source.SpreadMethod;
            foreach (var stop in source.GradientStops) brush.GradientStops.Add(new GradientStop(stop.Color, stop.Offset));
            return With(brush, source);
        }

        /// <summary>A brush for a drawing call: its color where that is all of it.</summary>
        internal static FerroPaint Paint(IBrush? brush)
        {
            if (brush is null) return default;
            if (brush is not ISolidColorBrush solid) return new FerroPaint { Object = HandleOf(brush), IsSet = 1 };
            uint argb = solid.Color.ToUInt32();
            if (solid.Opacity < 1.0) argb = (uint)Math.Clamp(Math.Round((argb >> 24) * solid.Opacity), 0, 255) << 24 | argb & 0x00FFFFFFu;
            return new FerroPaint { Argb = argb, IsSet = 1 };
        }

        /// <summary>A pen for a drawing call: its color and thickness where they are all of it.</summary>
        internal static FerroStroke Stroke(IPen? pen)
        {
            if (pen?.Brush is null) return default;
            bool plain = pen.Brush is ISolidColorBrush && pen.DashStyle?.Dashes is null or { Count: 0 } && pen.LineCap == PenLineCap.Flat && pen.LineJoin == PenLineJoin.Miter && pen.MiterLimit == 10.0;
            return plain ? new FerroStroke { Paint = Paint(pen.Brush), Thickness = pen.Thickness } : new FerroStroke { Object = HandleOf(pen), Thickness = pen.Thickness };
        }
    }

    /// <summary>The collection an object of the media is made of: the stops of a gradient, the parts of a group, the dashes
    /// of a line. FerroUI has the same one, and gets every change of it.</summary>
    internal sealed class MediaParts
    {
        private static readonly ConditionalWeakTable<AvaloniaObject, MediaParts> s_all = new();
        private IEnumerable? _parts;
        private NotifyCollectionChangedEventHandler? _handler;

        /// <summary>Gives an object its collection, or another one.</summary>
        internal static void Set(AvaloniaObject owner, IEnumerable? parts)
        {
            var known = s_all.GetOrCreateValue(owner);
            if (known._parts is INotifyCollectionChanged old) old.CollectionChanged -= known._handler;
            known._parts = parts;
            if (parts is INotifyCollectionChanged changing)
            {
                var weak = new WeakReference<AvaloniaObject>(owner);
                known._handler = (_, e) => { if (weak.TryGetTarget(out var owner)) Changed(owner, parts, e); };
                changing.CollectionChanged += known._handler;
            }
            Send(owner, 0, -1, parts);
        }

        private static void Changed(AvaloniaObject owner, IEnumerable parts, NotifyCollectionChangedEventArgs e)
        {
            bool whole = parts is IEnumerable<double> || e.Action is NotifyCollectionChangedAction.Reset or NotifyCollectionChangedAction.Move;
            if (whole) Send(owner, 0, -1, parts);
            else Send(owner, e.Action == NotifyCollectionChangedAction.Remove ? e.OldStartingIndex : e.NewStartingIndex, e.OldItems?.Count ?? 0, e.NewItems);
            owner.OnPartsChanged();
        }

        /// <summary>Puts parts in the place of <paramref name="removed"/> others, of all for a negative number.</summary>
        private static unsafe void Send(AvaloniaObject owner, int index, int removed, IEnumerable? parts)
        {
            var handle = owner.FerroHandle;
            if (handle == 0 || !FerroNative.IsAvailable) return;
            FerroSharedRing.FlushIfPending();
            if (owner is DashStyle || parts is IEnumerable<double>)
            {
                var dashes = (parts as IEnumerable<double>)?.ToArray();
                fixed (double* first = dashes) FerroImports.SetDashes(handle, first, dashes?.Length ?? -1);
                return;
            }
            var handles = parts?.Cast<object>().Select(NativeMedia.HandleOf).ToArray() ?? Array.Empty<ulong>();
            fixed (ulong* first = handles) FerroImports.SetParts(handle, index, removed, first, handles.Length);
        }
    }

    public partial class SolidColorBrush
    {
        public static SolidColorBrush Parse(string s) => new(Color.Parse(s));
    }

    public abstract partial class Brush
    {
        public static IBrush Parse(string s) => new ImmutableSolidColorBrush(Color.Parse(s));
    }

    public abstract partial class GradientBrush
    {
        protected internal GradientBrush() => GradientStops = new GradientStops();

        IReadOnlyList<IGradientStop> IGradientBrush.GradientStops => GradientStops;

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == GradientStopsProperty) MediaParts.Set(this, GradientStops);
        }
    }

    public sealed partial class LinearGradientBrush { public override IImmutableBrush ToImmutable() => new ImmutableLinearGradientBrush(this); }
    public sealed partial class RadialGradientBrush { public override IImmutableBrush ToImmutable() => new ImmutableRadialGradientBrush(this); }
    public sealed partial class ConicGradientBrush { public override IImmutableBrush ToImmutable() => new ImmutableConicGradientBrush(this); }

    public partial class DashStyle
    {
        public DashStyle(IEnumerable<double>? dashes, double offset) => (Dashes, Offset) = (new(dashes ?? Array.Empty<double>()), offset);

        public static IDashStyle Dash { get; } = new ImmutableDashStyle(new double[] { 2, 2 }, 1);
        public static IDashStyle Dot { get; } = new ImmutableDashStyle(new double[] { 0, 2 }, 0);
        public static IDashStyle DashDot { get; } = new ImmutableDashStyle(new double[] { 2, 2, 0, 2 }, 1);
        public static IDashStyle DashDotDot { get; } = new ImmutableDashStyle(new double[] { 2, 2, 0, 2, 0, 2 }, 1);

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == DashesProperty) MediaParts.Set(this, Dashes);
        }
    }

    public partial class Pen
    {
        public ImmutablePen ToImmutable() => new(NativeBrushes.ToImmutable(Brush), Thickness, NativeBrushes.ToImmutable(DashStyle), LineCap, LineJoin, MiterLimit);
    }

    public partial class ImageBrush
    {
        public IImmutableBrush ToImmutable() => new ImmutableImageBrush(this);
    }

    /// <summary>An image brush that does not change.</summary>
    internal sealed class ImmutableImageBrush(IImageBrush source) : ImmutableTileBrush(source), IImageBrush
    {
        public IImageBrushSource? Source { get; } = source.Source;
    }

    internal static class NativeBrushes
    {
        internal static IImmutableBrush? ToImmutable(IBrush? brush) => brush switch
        {
            null => null,
            IImmutableBrush immutable => immutable,
            IMutableBrush mutable => mutable.ToImmutable(),
            _ => throw new NotSupportedException($"A {brush.GetType().Name} has no form that does not change."),
        };

        internal static ImmutableDashStyle? ToImmutable(IDashStyle? style) => style as ImmutableDashStyle ?? (style as DashStyle)?.ToImmutable();
    }

    // ---- transforms: FerroUI has the same objects, so their changes are its own

    [global::FerroUI.Avalonia.Interop.FerroHears]
    public abstract partial class Transform
    {
        public event EventHandler? Changed;
        protected void RaiseChanged() => Changed?.Invoke(this, EventArgs.Empty);

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            RaiseChanged();
        }
    }

    public sealed partial class TranslateTransform
    {
        public TranslateTransform() { }
    }

    public sealed partial class RotateTransform
    {
        public RotateTransform() { }
    }

    public sealed partial class ScaleTransform
    {
        public ScaleTransform() { }
    }

    public sealed partial class MatrixTransform
    {
        public MatrixTransform() { }
    }

    public sealed partial class TransformGroup
    {
        private readonly List<Transform> _known = new();

        public TransformGroup() { if (!FerroObjects.IsTaking) Children = new Transforms(); }

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            if (change.Property == ChildrenProperty)
            {
                MediaParts.Set(this, Children);
                Watch();
            }
            base.OnOwnPropertyChanged(change);
        }

        internal override void OnPartsChanged()
        {
            Watch();
            RaiseChanged();
        }

        private void Watch()
        {
            foreach (var child in _known) child.Changed -= OnChildChanged;
            _known.Clear();
            if (Children != null) _known.AddRange(Children);
            foreach (var child in _known) child.Changed += OnChildChanged;
        }

        private void OnChildChanged(object? sender, EventArgs e) => RaiseChanged();

        public override Matrix Value
        {
            get
            {
                var value = Matrix.Identity;
                foreach (var child in _known) value *= child.Value;
                return value;
            }
        }
    }

    // ---- drawings

    public partial class DrawingGroup
    {
        private DrawingCollection _children = new();

        public DrawingGroup() => MediaParts.Set(this, _children);

        [global::Avalonia.Metadata.Content]
        public DrawingCollection Children
        {
            get => _children;
            set
            {
                var old = _children;
                if (!SetAndRaise(ChildrenProperty, ref _children, value)) return;
                MediaParts.Set(this, value);
            }
        }

        public DrawingContext Open() => new FerroDrawingContext(FerroImports.GroupDraw(FerroHandle), isOwn: true);
    }

    public abstract unsafe partial class Drawing
    {
        /// <summary>The bounds of what is drawn, as FerroUI measures them.</summary>
        private protected Rect NativeBounds()
        {
            double* bounds = stackalloc double[4];
            return FerroImports.DrawingBounds(FerroHandle, bounds) == 0 ? new Rect(bounds[0], bounds[1], bounds[2], bounds[3]) : default;
        }
    }

    public partial class GeometryDrawing { public override Rect GetBounds() => NativeBounds(); }
    public partial class ImageDrawing { public override Rect GetBounds() => NativeBounds(); }
    public partial class GlyphRunDrawing { public override Rect GetBounds() => NativeBounds(); }
    public partial class DrawingGroup { public override Rect GetBounds() => NativeBounds(); }

    [global::FerroUI.Avalonia.Interop.FerroHears]
    public partial class DrawingImage
    {
        public event EventHandler? Invalidated;
        protected void RaiseInvalidated(EventArgs e) => Invalidated?.Invoke(this, e);
        void IImage.Draw(DrawingContext context, Rect sourceRect, Rect destRect) => context.DrawNativeImage(FerroHandle, sourceRect, destRect);

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            RaiseInvalidated(EventArgs.Empty);
        }
    }

    // ---- geometries

    [global::FerroUI.Avalonia.Interop.FerroHears]
    public abstract unsafe partial class Geometry
    {
        public event EventHandler? Changed;

        protected void InvalidateGeometry() => Changed?.Invoke(this, EventArgs.Empty);
        protected static void AffectsGeometry(params AvaloniaProperty[] properties) { }

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            InvalidateGeometry();
        }

        internal override void OnPartsChanged() => InvalidateGeometry();

        private Rect BoundsWith(FerroStroke* stroke)
        {
            double* bounds = stackalloc double[4];
            return FerroImports.GeometryBounds(Current, stroke, bounds) == 0 ? new Rect(bounds[0], bounds[1], bounds[2], bounds[3]) : default;
        }

        /// <summary>The geometry of FerroUI with the values .NET has now.</summary>
        internal ulong Current
        {
            get
            {
                FerroSharedRing.FlushIfPending();
                return FerroHandle;
            }
        }

        /// <summary>The outline as the text of a path, for a canvas of .NET.</summary>
        internal string PathText => Encoding.UTF8.GetString(Imaging.NativeBytes.Of((write, state) => FerroImports.GeometryPath(Current, write, state)).ToArray());

        public bool StrokeContains(IPen? pen, Point point)
        {
            var stroke = NativeMedia.Stroke(pen);
            return FerroImports.GeometryContains(Current, &stroke, point.X, point.Y);
        }

        public bool TryGetPointAndTangentAtDistance(double distance, out Point point, out Point tangent)
        {
            double* values = stackalloc double[4];
            bool found = FerroImports.GeometryPoint(Current, distance, values);
            (point, tangent) = found ? (new Point(values[0], values[1]), new Point(values[2], values[3])) : default;
            return found;
        }
    }

    public partial class StreamGeometry
    {
        [ThreadStatic] private static ulong s_made;

        public StreamGeometry() { }

        /// <summary>The geometry of FerroUI behind a handle, which it takes over.</summary>
        internal static StreamGeometry Of(ulong handle)
        {
            s_made = handle;
            try { return new StreamGeometry(); }
            finally { s_made = 0; }
        }

        protected override ulong CreateNativeFerroHandle() => s_made != 0 ? System.Threading.Interlocked.Exchange(ref s_made, 0) : base.CreateNativeFerroHandle();

        public StreamGeometryContext Open() => new(this);

        public override Geometry Clone()
        {
            var clone = Of(FerroImports.GeometryClone(Current));
            clone.Transform = Transform;
            return clone;
        }

        internal void OnClosed() => InvalidateGeometry();
    }

    /// <summary>Takes the figures of a geometry as numbers and gives them to FerroUI at the end.</summary>
    public partial class StreamGeometryContext
    {
        private readonly StreamGeometry? _owner;
        private readonly Platform.IGeometryContext? _inner;
        [ThreadStatic] private static double[]? s_kept;
        private double[]? _values;
        private int _count;

        internal StreamGeometryContext(StreamGeometry owner)
        {
            _owner = owner;
            if (owner is PathGeometry path) _inner = new Visuals.Platform.PathGeometryContext(path);
            else (_values, s_kept) = (s_kept ?? new double[256], null);
        }

        public StreamGeometryContext(Platform.IStreamGeometryContextImpl impl) => _inner = impl;

        /// <summary>The place of a command and its numbers.</summary>
        private Span<double> Next(int command, int count)
        {
            if (_values is not { } values) throw new ObjectDisposedException(nameof(StreamGeometryContext));
            if (_count + count + 1 > values.Length) Array.Resize(ref _values, Math.Max(values.Length * 2, _count + count + 1));
            _values![_count] = command;
            var place = _values.AsSpan(_count + 1, count);
            _count += count + 1;
            return place;
        }

        private static void Put(Span<double> place, int at, Point point) => (place[at], place[at + 1]) = (point.X, point.Y);
        private static double Flag(bool value) => value ? 1 : 0;

        public void BeginFigure(Point startPoint, bool isFilled = true)
        {
            if (_inner != null) { _inner.BeginFigure(startPoint, isFilled); return; }
            var place = Next(0, 3);
            Put(place, 0, startPoint);
            place[2] = Flag(isFilled);
        }

        public void LineTo(Point point, bool isStroked = true)
        {
            if (_inner != null) { _inner.LineTo(point, isStroked); return; }
            var place = Next(1, 3);
            Put(place, 0, point);
            place[2] = Flag(isStroked);
        }

        public void CubicBezierTo(Point controlPoint1, Point controlPoint2, Point endPoint, bool isStroked = true)
        {
            if (_inner != null) { _inner.CubicBezierTo(controlPoint1, controlPoint2, endPoint, isStroked); return; }
            var place = Next(2, 7);
            Put(place, 0, controlPoint1);
            Put(place, 2, controlPoint2);
            Put(place, 4, endPoint);
            place[6] = Flag(isStroked);
        }

        public void QuadraticBezierTo(Point controlPoint, Point endPoint, bool isStroked = true)
        {
            if (_inner != null) { _inner.QuadraticBezierTo(controlPoint, endPoint, isStroked); return; }
            var place = Next(3, 5);
            Put(place, 0, controlPoint);
            Put(place, 2, endPoint);
            place[4] = Flag(isStroked);
        }

        public void ArcTo(Point point, Size size, double rotationAngle, bool isLargeArc, SweepDirection sweepDirection, bool isStroked = true)
        {
            if (_inner != null) { _inner.ArcTo(point, size, rotationAngle, isLargeArc, sweepDirection, isStroked); return; }
            Arc(4, point, size, rotationAngle, isLargeArc, sweepDirection, isStroked);
        }

        public void PreciseArcTo(Point point, Size size, double rotationAngle, bool isLargeArc, SweepDirection sweepDirection)
        {
            if (_inner != null) { _inner.ArcTo(point, size, rotationAngle, isLargeArc, sweepDirection); return; }
            Arc(5, point, size, rotationAngle, isLargeArc, sweepDirection, true);
        }

        private void Arc(int command, Point point, Size size, double angle, bool isLarge, SweepDirection direction, bool isStroked)
        {
            var place = Next(command, 8);
            Put(place, 0, point);
            (place[2], place[3], place[4], place[5], place[6], place[7]) = (size.Width, size.Height, angle, Flag(isLarge), Flag(direction == SweepDirection.Clockwise), Flag(isStroked));
        }

        public void EndFigure(bool isClosed)
        {
            if (_inner != null) _inner.EndFigure(isClosed);
            else Next(6, 1)[0] = Flag(isClosed);
        }

        public void SetFillRule(FillRule fillRule)
        {
            if (_inner != null) _inner.SetFillRule(fillRule);
            else Next(7, 1)[0] = (int)fillRule;
        }

        public unsafe void Dispose()
        {
            _inner?.Dispose();
            if (_values is not { } values) return;
            _values = null;
            fixed (double* first = values) FerroImports.GeometrySetFigures(_owner!.FerroHandle, first, _count);
            if (values.Length <= 4096) s_kept = values;
            _owner!.OnClosed();
        }
    }

    public partial class RectangleGeometry
    {
        public RectangleGeometry() { }
        public RectangleGeometry(Rect rect) => Rect = rect;
        public RectangleGeometry(Rect rect, double radiusX, double radiusY) => (Rect, RadiusX, RadiusY) = (rect, radiusX, radiusY);
    }

    public partial class EllipseGeometry
    {
        public EllipseGeometry() { }
    }

    public partial class LineGeometry
    {
        public LineGeometry() { }
    }

    public partial class GeometryGroup
    {
        private GeometryCollection _children = null!;

        public GeometryGroup() { if (!FerroObjects.IsTaking) Children = new GeometryCollection(); }

        [global::Avalonia.Metadata.Content]
        public GeometryCollection Children
        {
            get => _children;
            set
            {
                var old = _children;
                if (ReferenceEquals(old, value)) return;
                _children = value;
                OnChildrenChanged(old, value);
                RaisePropertyChanged(ChildrenProperty, old!, value!);
            }
        }

        protected void OnChildrenChanged(GeometryCollection? oldChildren, GeometryCollection? newChildren)
        {
            if (oldChildren != null && ReferenceEquals(oldChildren.Parent, this)) oldChildren.Parent = null!;
            if (newChildren != null) newChildren.Parent = this;
            MediaParts.Set(this, newChildren);
        }

        public override Geometry Clone()
        {
            var clone = new GeometryGroup { FillRule = FillRule, Transform = Transform };
            foreach (var child in _children ?? new()) clone.Children.Add(child.Clone());
            return clone;
        }
    }

    public partial class PolylineGeometry
    {
        public static readonly StyledProperty<bool> IsFilledProperty = AvaloniaProperty.Register<PolylineGeometry, bool>(nameof(IsFilled));
        public static readonly DirectProperty<PolylineGeometry, IList<Point>> PointsProperty =
            AvaloniaProperty.RegisterDirect<PolylineGeometry, IList<Point>>(nameof(Points), o => o.Points, (o, v) => o.Points = v);

        private IList<Point> _points = null!;

        public PolylineGeometry() { if (!FerroObjects.IsTaking) Points = new Points(); }
        public PolylineGeometry(IEnumerable<Point> points, bool isFilled) : this(points, isFilled, FillRule.EvenOdd) { }
        public PolylineGeometry(IEnumerable<Point> points, bool isFilled, FillRule fillRule)
            => (FillRule, IsFilled, Points) = (fillRule, isFilled, new Points(points));

        public FillRule FillRule { get; private set; }

        [global::Avalonia.Metadata.Content]
        public IList<Point> Points
        {
            get => _points;
            set
            {
                var old = _points;
                if (ReferenceEquals(old, value)) return;
                if (old is INotifyCollectionChanged before) before.CollectionChanged -= OnPointsChanged;
                _points = value ?? new Points();
                if (_points is INotifyCollectionChanged now) now.CollectionChanged += OnPointsChanged;
                Send();
                RaisePropertyChanged(PointsProperty, old!, _points);
            }
        }

        private void OnPointsChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            Send();
            InvalidateGeometry();
        }

        private void Send() => SyncPropertyToFerro(PointsProperty, null, _points);

        public override Geometry Clone() => new PolylineGeometry((IEnumerable<Point>)Points, IsFilled, FillRule) { Transform = Transform };
    }

    [global::FerroUI.Avalonia.Interop.FerroHears]
    public sealed partial class PathFigure
    {
        private PathSegments? _segments;

        public PathFigure() => Segments = new PathSegments();

        [global::Avalonia.Metadata.Content]
        public PathSegments? Segments
        {
            get => _segments;
            set
            {
                var old = _segments;
                if (ReferenceEquals(old, value)) return;
                _segments = value;
                MediaParts.Set(this, value);
                _watch?.Dispose();
                _watch = value?.ForEachItem(segment => { segment.Figure = this; Geometry?.OnPartChanged(); }, segment => { segment.Figure = null; Geometry?.OnPartChanged(); }, static () => { });
                RaisePropertyChanged(SegmentsProperty, old!, value!);
            }
        }

        private IDisposable? _watch;

        /// <summary>The geometry that has the figure, which is another one when a part of it changes.</summary>
        internal PathGeometry? Geometry { get; set; }

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            Geometry?.OnPartChanged();
        }
    }

    [global::FerroUI.Avalonia.Interop.FerroHears]
    public abstract partial class PathSegment
    {
        internal PathFigure? Figure { get; set; }

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            Figure?.Geometry?.OnPartChanged();
        }
    }

    public sealed partial class LineSegment { public override string ToString() => FormattableString.Invariant($"L {Point}"); }
    public sealed partial class BezierSegment { public override string ToString() => FormattableString.Invariant($"C {Point1} {Point2} {Point3}"); }
    public sealed partial class QuadraticBezierSegment { public override string ToString() => FormattableString.Invariant($"Q {Point1} {Point2}"); }

    public sealed partial class ArcSegment
    {
        public override string ToString() => FormattableString.Invariant($"A {Size} {RotationAngle} {(IsLargeArc ? 1 : 0)} {(int)SweepDirection} {Point}");
    }

    public partial class PathGeometry
    {
        private PathFigures? _figures;

        public PathGeometry() { if (!FerroObjects.IsTaking) Figures = new PathFigures(); }

        [global::Avalonia.Metadata.Content]
        public PathFigures? Figures
        {
            get => _figures;
            set
            {
                var old = _figures;
                if (ReferenceEquals(old, value)) return;
                _figures = value;
                MediaParts.Set(this, value);
                _watch?.Dispose();
                _watch = value?.ForEachItem(figure => { figure.Geometry = this; OnPartChanged(); }, figure => { figure.Geometry = null; OnPartChanged(); }, static () => { });
                RaisePropertyChanged(FiguresProperty, old!, value!);
            }
        }

        private IDisposable? _watch;

        internal void OnPartChanged() => InvalidateGeometry();

        public static new PathGeometry Parse(string pathData)
        {
            var geometry = new PathGeometry();
            using var context = new Visuals.Platform.PathGeometryContext(geometry);
            using var parser = new PathMarkupParser(context);
            parser.Parse(pathData);
            return geometry;
        }

        public override Geometry Clone()
        {
            var clone = new PathGeometry { FillRule = FillRule, Transform = Transform };
            foreach (var figure in _figures ?? new PathFigures())
            {
                var copy = new PathFigure { StartPoint = figure.StartPoint, IsClosed = figure.IsClosed, IsFilled = figure.IsFilled };
                foreach (var segment in figure.Segments ?? new PathSegments()) copy.Segments!.Add(Copy(segment));
                clone.Figures!.Add(copy);
            }
            return clone;
        }

        private static PathSegment Copy(PathSegment segment) => segment switch
        {
            LineSegment line => new LineSegment { Point = line.Point, IsStroked = line.IsStroked },
            BezierSegment curve => new BezierSegment { Point1 = curve.Point1, Point2 = curve.Point2, Point3 = curve.Point3, IsStroked = curve.IsStroked },
            QuadraticBezierSegment curve => new QuadraticBezierSegment { Point1 = curve.Point1, Point2 = curve.Point2, IsStroked = curve.IsStroked },
            ArcSegment arc => new ArcSegment { Point = arc.Point, Size = arc.Size, RotationAngle = arc.RotationAngle, IsLargeArc = arc.IsLargeArc, SweepDirection = arc.SweepDirection, IsStroked = arc.IsStroked },
            PolyLineSegment lines => new PolyLineSegment(new Points(lines.Points ?? (IEnumerable<Point>)Array.Empty<Point>())) { IsStroked = lines.IsStroked },
            _ => segment,
        };
    }
}

namespace Avalonia
{
    public partial class AvaloniaObject
    {
        /// <summary>The collection the object is made of has other parts.</summary>
        internal virtual void OnPartsChanged() { }
    }
}
