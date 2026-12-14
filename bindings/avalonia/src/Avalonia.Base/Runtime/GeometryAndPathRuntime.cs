#nullable enable
using System;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.Globalization;
using System.IO;
using Avalonia.Collections;
using Avalonia.Media.Immutable;
using Avalonia.Platform;
using Avalonia.Visuals.Platform;

namespace Avalonia.Media
{
    public partial class TextDecorationCollection
    {
        public TextDecorationCollection() { }
        public TextDecorationCollection(IEnumerable<TextDecoration> textDecorations) : base(textDecorations) { }

        public static TextDecorationCollection Parse(string s)
        {
            if (string.IsNullOrWhiteSpace(s))
                throw new ArgumentException("Could not parse text decoration.", nameof(s));

            var locations = new List<TextDecorationLocation>();
            foreach (var part in s.Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries))
            {
                if (!Enum.TryParse<TextDecorationLocation>(part, ignoreCase: true, out var loc))
                    throw new ArgumentException("Could not parse text decoration.", nameof(s));
                if (locations.Contains(loc))
                    throw new ArgumentException("Text decoration already specified.", nameof(s));
                locations.Add(loc);
            }

            if (locations.Count == 1)
            {
                return locations[0] switch
                {
                    TextDecorationLocation.Underline => TextDecorations.Underline,
                    TextDecorationLocation.Strikethrough => TextDecorations.Strikethrough,
                    TextDecorationLocation.Overline => TextDecorations.Overline,
                    TextDecorationLocation.Baseline => TextDecorations.Baseline,
                    _ => new TextDecorationCollection(new[] { new TextDecoration { Location = locations[0] } }),
                };
            }

            var result = new TextDecorationCollection();
            foreach (var loc in locations)
                result.Add(new TextDecoration { Location = loc });
            return result;
        }
    }

    public static partial class TextDecorations
    {
        public static TextDecorationCollection Underline { get; } = new(new[] { new TextDecoration { Location = TextDecorationLocation.Underline } });
        public static TextDecorationCollection Strikethrough { get; } = new(new[] { new TextDecoration { Location = TextDecorationLocation.Strikethrough } });
        public static TextDecorationCollection Overline { get; } = new(new[] { new TextDecoration { Location = TextDecorationLocation.Overline } });
        public static TextDecorationCollection Baseline { get; } = new(new[] { new TextDecoration { Location = TextDecorationLocation.Baseline } });
    }

    public abstract partial class PathSegment
    {
        internal event EventHandler? Changed;
        protected PathSegment() { }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            Changed?.Invoke(this, EventArgs.Empty);
        }
    }

    public sealed partial class PathFigure
    {
        private PathSegments? _segments;
        private IDisposable? _segmentsObserver;
        internal event EventHandler? SegmentsInvalidated;

        public PathFigure()
        {
            Segments = new PathSegments();
        }

        public PathSegments? Segments
        {
            get => _segments;
            set
            {
                if (ReferenceEquals(_segments, value)) return;
                var old = _segments;
                _segmentsObserver?.Dispose();
                _segments = value;
                if (_segments != null)
                {
                    _segmentsObserver = _segments.ForEachItem(
                        s => { s.Changed += OnSegmentChanged; SegmentsInvalidated?.Invoke(this, EventArgs.Empty); },
                        s => { s.Changed -= OnSegmentChanged; SegmentsInvalidated?.Invoke(this, EventArgs.Empty); },
                        () => SegmentsInvalidated?.Invoke(this, EventArgs.Empty));
                }
                RaisePropertyChanged(SegmentsProperty, old!, value!);
                SegmentsInvalidated?.Invoke(this, EventArgs.Empty);
            }
        }

        private void OnSegmentChanged(object? sender, EventArgs e)
            => SegmentsInvalidated?.Invoke(this, EventArgs.Empty);

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            SegmentsInvalidated?.Invoke(this, EventArgs.Empty);
        }

        public override string ToString()
        {
            var segs = _segments != null && _segments.Count > 0
                ? " " + string.Join(" ", _segments)
                : string.Empty;
            return FormattableString.Invariant($"M {StartPoint}{segs}{(IsClosed ? "Z" : "")}");
        }
    }

    public sealed partial class LineSegment
    {
        public override string ToString() => FormattableString.Invariant($"L {Point}");
    }

    public sealed partial class BezierSegment
    {
        public override string ToString() => FormattableString.Invariant($"C {Point1} {Point2} {Point3}");
    }

    public sealed partial class QuadraticBezierSegment
    {
        public override string ToString() => FormattableString.Invariant($"Q {Point1} {Point2}");
    }

    public sealed partial class ArcSegment
    {
        public override string ToString()
            => FormattableString.Invariant($"A {Size} {RotationAngle} {(IsLargeArc ? 1 : 0)} {(int)SweepDirection} {Point}");
    }

    public sealed partial class PathFigures
    {
        public PathFigures() { }

        public static PathFigures Parse(string pathData)
            => PathGeometry.Parse(pathData).Figures ?? new PathFigures();
    }

    public partial class PathGeometry
    {
        private PathFigures? _figures;
        private IDisposable? _figuresObserver;

        public PathGeometry()
        {
            Figures = new PathFigures();
        }

        public PathFigures? Figures
        {
            get => _figures;
            set
            {
                if (ReferenceEquals(_figures, value)) return;
                var old = _figures;
                _figuresObserver?.Dispose();
                _figures = value;
                if (_figures != null)
                {
                    _figuresObserver = _figures.ForEachItem(
                        f => { f.SegmentsInvalidated += OnFigureInvalidated; InvalidateGeometry(); },
                        f => { f.SegmentsInvalidated -= OnFigureInvalidated; InvalidateGeometry(); },
                        InvalidateGeometry);
                }
                RaisePropertyChanged(FiguresProperty, old!, value!);
                InvalidateGeometry();
            }
        }

        private void OnFigureInvalidated(object? sender, EventArgs e) => InvalidateGeometry();

        public static new PathGeometry Parse(string pathData)
        {
            var pathGeometry = new PathGeometry();
            using (var context = new PathGeometryContext(pathGeometry))
            using (var parser = new PathMarkupParser(context))
            {
                parser.Parse(pathData);
            }
            return pathGeometry;
        }

        public override Geometry Clone()
        {
            var clone = new PathGeometry { FillRule = FillRule, Transform = Transform };
            if (_figures != null && clone.Figures != null)
            {
                foreach (var f in _figures)
                {
                    var cf = new PathFigure
                    {
                        StartPoint = f.StartPoint,
                        IsClosed = f.IsClosed,
                        IsFilled = f.IsFilled,
                    };
                    if (f.Segments != null && cf.Segments != null)
                    {
                        foreach (var seg in f.Segments)
                        {
                            PathSegment clonedSeg = seg switch
                            {
                                LineSegment ls => new LineSegment { Point = ls.Point },
                                BezierSegment bs => new BezierSegment { Point1 = bs.Point1, Point2 = bs.Point2, Point3 = bs.Point3 },
                                QuadraticBezierSegment qs => new QuadraticBezierSegment { Point1 = qs.Point1, Point2 = qs.Point2 },
                                ArcSegment arc => new ArcSegment { Point = arc.Point, Size = arc.Size, RotationAngle = arc.RotationAngle, IsLargeArc = arc.IsLargeArc, SweepDirection = arc.SweepDirection },
                                PolyLineSegment pls => new PolyLineSegment(pls.Points != null ? new Points(pls.Points) : new Points()),
                                _ => seg,
                            };
                            cf.Segments.Add(clonedSeg);
                        }
                    }
                    clone.Figures.Add(cf);
                }
            }
            return clone;
        }

        internal override Rect GetLocalBounds()
        {
            if (_figures == null || _figures.Count == 0) return default;
            double minX = double.PositiveInfinity, minY = double.PositiveInfinity;
            double maxX = double.NegativeInfinity, maxY = double.NegativeInfinity;
            void Include(Point p)
            {
                if (p.X < minX) minX = p.X;
                if (p.Y < minY) minY = p.Y;
                if (p.X > maxX) maxX = p.X;
                if (p.Y > maxY) maxY = p.Y;
            }
            foreach (var fig in _figures)
            {
                Include(fig.StartPoint);
                if (fig.Segments == null) continue;
                foreach (var seg in fig.Segments)
                {
                    switch (seg)
                    {
                        case LineSegment ls: Include(ls.Point); break;
                        case BezierSegment bs: Include(bs.Point1); Include(bs.Point2); Include(bs.Point3); break;
                        case QuadraticBezierSegment qs: Include(qs.Point1); Include(qs.Point2); break;
                        case ArcSegment asg: Include(asg.Point); break;
                        case PolyLineSegment ps when ps.Points != null:
                            foreach (var pt in ps.Points) Include(pt);
                            break;
                    }
                }
            }
            return double.IsInfinity(minX) ? default : new Rect(minX, minY, Math.Max(0, maxX - minX), Math.Max(0, maxY - minY));
        }

        public override string ToString()
        {
            var figuresString = _figures is not null ? string.Join(" ", _figures) : string.Empty;
            return FormattableString.Invariant($"{(FillRule != FillRule.EvenOdd ? "F1 " : "")}{figuresString}");
        }
    }

    public partial class RectangleGeometry
    {
        static RectangleGeometry()
        {
            AffectsGeometry(RectProperty, RadiusXProperty, RadiusYProperty);
        }

        public RectangleGeometry() { }
        public RectangleGeometry(Rect rect) { Rect = rect; }
        public RectangleGeometry(Rect rect, double radiusX, double radiusY)
        {
            Rect = rect;
            RadiusX = radiusX;
            RadiusY = radiusY;
        }

        internal override Rect GetLocalBounds() => Rect;

        public override Geometry Clone()
            => new RectangleGeometry(Rect, RadiusX, RadiusY) { Transform = Transform };
    }

    public partial class EllipseGeometry
    {
        static EllipseGeometry()
        {
            AffectsGeometry(RectProperty, CenterProperty, RadiusXProperty, RadiusYProperty);
        }

        public EllipseGeometry() { }
        public EllipseGeometry(Rect rect) { Rect = rect; }

        internal override Rect GetLocalBounds()
        {
            var r = Rect;
            if (r.Width > 0 || r.Height > 0) return r;
            if (RadiusX > 0 || RadiusY > 0)
                return new Rect(Center.X - RadiusX, Center.Y - RadiusY, RadiusX * 2, RadiusY * 2);
            return r;
        }

        public override Geometry Clone()
        {
            var clone = new EllipseGeometry(Rect)
            {
                Center = Center,
                RadiusX = RadiusX,
                RadiusY = RadiusY,
                Transform = Transform,
            };
            return clone;
        }
    }

    public partial class LineGeometry
    {
        static LineGeometry()
        {
            AffectsGeometry(StartPointProperty, EndPointProperty);
        }

        public LineGeometry() { }
        public LineGeometry(Point startPoint, Point endPoint)
        {
            StartPoint = startPoint;
            EndPoint = endPoint;
        }

        internal override Rect GetLocalBounds()
        {
            double x1 = Math.Min(StartPoint.X, EndPoint.X);
            double y1 = Math.Min(StartPoint.Y, EndPoint.Y);
            double x2 = Math.Max(StartPoint.X, EndPoint.X);
            double y2 = Math.Max(StartPoint.Y, EndPoint.Y);
            return new Rect(x1, y1, x2 - x1, y2 - y1);
        }

        public override Geometry Clone()
            => new LineGeometry(StartPoint, EndPoint) { Transform = Transform };
    }

    public partial class CombinedGeometry
    {
        static CombinedGeometry()
        {
            AffectsGeometry(Geometry1Property, Geometry2Property, GeometryCombineModeProperty);
        }

        internal override Rect GetLocalBounds()
        {
            var b1 = Geometry1?.Bounds ?? default;
            var b2 = Geometry2?.Bounds ?? default;
            if (b1 == default) return b2;
            if (b2 == default) return b1;
            return b1.Union(b2);
        }

        public override Geometry Clone()
            => new CombinedGeometry
            {
                Geometry1 = Geometry1?.Clone()!,
                Geometry2 = Geometry2?.Clone()!,
                GeometryCombineMode = GeometryCombineMode,
                Transform = Transform,
            };
    }

    public partial class GeometryGroup
    {
        private GeometryCollection _children = null!;
        private IDisposable? _childrenObserver;

        public GeometryGroup()
        {
            Children = new GeometryCollection();
        }

        public GeometryCollection Children
        {
            get => _children;
            set
            {
                if (ReferenceEquals(_children, value)) return;
                var old = _children;
                _children = value;
                OnChildrenChanged(old, value);
                RaisePropertyChanged(ChildrenProperty, old!, value!);
            }
        }

        protected void OnChildrenChanged(GeometryCollection? oldChildren, GeometryCollection? newChildren)
        {
            _childrenObserver?.Dispose();
            if (oldChildren != null && ReferenceEquals(oldChildren.Parent, this))
                oldChildren.Parent = null!;
            if (newChildren != null)
            {
                newChildren.Parent = this;
                _childrenObserver = newChildren.ForEachItem(
                    g => { g.Changed += OnChildChanged; InvalidateGeometry(); },
                    g => { g.Changed -= OnChildChanged; InvalidateGeometry(); },
                    InvalidateGeometry);
            }
            InvalidateGeometry();
        }

        private void OnChildChanged(object? sender, EventArgs e) => InvalidateGeometry();

        internal override Rect GetLocalBounds()
        {
            if (_children == null || _children.Count == 0) return default;
            Rect acc = default;
            bool has = false;
            foreach (var c in _children)
            {
                var b = c.Bounds;
                acc = has ? acc.Union(b) : b;
                has = true;
            }
            return acc;
        }

        public override Geometry Clone()
        {
            var clone = new GeometryGroup { FillRule = FillRule, Transform = Transform };
            if (_children != null)
            {
                foreach (var c in _children)
                    clone.Children.Add(c.Clone());
            }
            return clone;
        }
    }

    public sealed partial class RadialGradientBrush
    {
        public override IImmutableBrush ToImmutable() => new ImmutableRadialGradientBrush(this);
    }

    public partial class PathMarkupParser
    {
        private static readonly Dictionary<char, Command> s_commands = new()
        {
            { 'F', Command.FillRule },
            { 'M', Command.Move },
            { 'L', Command.Line },
            { 'H', Command.HorizontalLine },
            { 'V', Command.VerticalLine },
            { 'Q', Command.QuadraticBezierCurve },
            { 'T', Command.SmoothQuadraticBezierCurve },
            { 'C', Command.CubicBezierCurve },
            { 'S', Command.SmoothCubicBezierCurve },
            { 'A', Command.Arc },
            { 'Z', Command.Close },
        };

        private IGeometryContext? _geometryContext;
        private Point _currentPoint;
        private Point? _beginFigurePoint;
        private Point? _previousControlPoint;
        private bool _isOpen;
        private bool _isDisposed;

        public PathMarkupParser(IGeometryContext geometryContext)
        {
            _geometryContext = geometryContext ?? throw new ArgumentNullException(nameof(geometryContext));
        }

        protected internal PathMarkupParser() { }

        private enum Command
        {
            None, FillRule, Move, Line, HorizontalLine, VerticalLine,
            CubicBezierCurve, QuadraticBezierCurve, SmoothCubicBezierCurve,
            SmoothQuadraticBezierCurve, Arc, Close
        }

        void IDisposable.Dispose() => Dispose(true);

        protected virtual void Dispose(bool disposing)
        {
            if (_isDisposed) return;
            if (disposing) _geometryContext = null;
            _isDisposed = true;
        }

        private void ThrowIfDisposed()
        {
            if (_isDisposed || _geometryContext is null)
                throw new ObjectDisposedException(nameof(PathMarkupParser));
        }

        private static Point MirrorControlPoint(Point controlPoint, Point center)
        {
            var dir = controlPoint - center;
            return center + (-dir);
        }

        public void Parse(string pathData)
        {
            ThrowIfDisposed();
            var span = pathData.AsSpan();
            _currentPoint = new Point();

            while (!span.IsEmpty)
            {
                if (!ReadCommand(ref span, out var command, out var relative))
                    break;

                bool initialCommand = true;
                do
                {
                    if (!initialCommand)
                        span = ReadSeparator(span);

                    switch (command)
                    {
                        case Command.None: break;
                        case Command.FillRule: SetFillRule(ref span); break;
                        case Command.Move: AddMove(ref span, relative); break;
                        case Command.Line: AddLine(ref span, relative); break;
                        case Command.HorizontalLine: AddHorizontalLine(ref span, relative); break;
                        case Command.VerticalLine: AddVerticalLine(ref span, relative); break;
                        case Command.CubicBezierCurve: AddCubicBezierCurve(ref span, relative); break;
                        case Command.QuadraticBezierCurve: AddQuadraticBezierCurve(ref span, relative); break;
                        case Command.SmoothCubicBezierCurve: AddSmoothCubicBezierCurve(ref span, relative); break;
                        case Command.SmoothQuadraticBezierCurve: AddSmoothQuadraticBezierCurve(ref span, relative); break;
                        case Command.Arc: AddArc(ref span, relative); break;
                        case Command.Close: CloseFigure(); break;
                        default: throw new NotSupportedException("Unsupported command");
                    }

                    initialCommand = false;
                } while (PeekArgument(span));
            }

            if (_isOpen)
                _geometryContext!.EndFigure(false);
        }

        private void CreateFigure()
        {
            ThrowIfDisposed();
            if (_isOpen) _geometryContext!.EndFigure(false);
            _geometryContext!.BeginFigure(_currentPoint);
            _beginFigurePoint = _currentPoint;
            _isOpen = true;
        }

        private void SetFillRule(scoped ref ReadOnlySpan<char> span)
        {
            ThrowIfDisposed();
            if (!ReadArgument(ref span, out var fillRule) || fillRule.Length != 1)
                throw new InvalidDataException("Invalid fill rule.");
            var rule = fillRule[0] switch
            {
                '0' => FillRule.EvenOdd,
                '1' => FillRule.NonZero,
                _ => throw new InvalidDataException("Invalid fill rule")
            };
            _geometryContext!.SetFillRule(rule);
        }

        private void CloseFigure()
        {
            ThrowIfDisposed();
            if (_isOpen)
            {
                _geometryContext!.EndFigure(true);
                if (_beginFigurePoint != null)
                {
                    _currentPoint = _beginFigurePoint.Value;
                    _beginFigurePoint = null;
                }
            }
            _previousControlPoint = null;
            _isOpen = false;
        }

        private void AddMove(ref ReadOnlySpan<char> span, bool relative)
        {
            _currentPoint = relative ? ReadRelativePoint(ref span, _currentPoint) : ReadPoint(ref span);
            CreateFigure();
            while (PeekArgument(span))
            {
                span = ReadSeparator(span);
                AddLine(ref span, relative);
            }
        }

        private void AddLine(ref ReadOnlySpan<char> span, bool relative)
        {
            ThrowIfDisposed();
            var next = relative ? ReadRelativePoint(ref span, _currentPoint) : ReadPoint(ref span);
            if (!_isOpen) CreateFigure();
            _geometryContext!.LineTo(next);
            _currentPoint = next;
        }

        private void AddHorizontalLine(ref ReadOnlySpan<char> span, bool relative)
        {
            ThrowIfDisposed();
            var next = relative
                ? new Point(_currentPoint.X + ReadDouble(ref span), _currentPoint.Y)
                : _currentPoint.WithX(ReadDouble(ref span));
            if (!_isOpen) CreateFigure();
            _geometryContext!.LineTo(next);
            _currentPoint = next;
        }

        private void AddVerticalLine(ref ReadOnlySpan<char> span, bool relative)
        {
            ThrowIfDisposed();
            var next = relative
                ? new Point(_currentPoint.X, _currentPoint.Y + ReadDouble(ref span))
                : _currentPoint.WithY(ReadDouble(ref span));
            if (!_isOpen) CreateFigure();
            _geometryContext!.LineTo(next);
            _currentPoint = next;
        }

        private void AddCubicBezierCurve(ref ReadOnlySpan<char> span, bool relative)
        {
            ThrowIfDisposed();
            var point1 = relative ? ReadRelativePoint(ref span, _currentPoint) : ReadPoint(ref span);
            span = ReadSeparator(span);
            var point2 = relative ? ReadRelativePoint(ref span, _currentPoint) : ReadPoint(ref span);
            _previousControlPoint = point2;
            span = ReadSeparator(span);
            var point3 = relative ? ReadRelativePoint(ref span, _currentPoint) : ReadPoint(ref span);
            if (!_isOpen) CreateFigure();
            _geometryContext!.CubicBezierTo(point1, point2, point3);
            _currentPoint = point3;
        }

        private void AddQuadraticBezierCurve(ref ReadOnlySpan<char> span, bool relative)
        {
            ThrowIfDisposed();
            var start = relative ? ReadRelativePoint(ref span, _currentPoint) : ReadPoint(ref span);
            _previousControlPoint = start;
            span = ReadSeparator(span);
            var end = relative ? ReadRelativePoint(ref span, _currentPoint) : ReadPoint(ref span);
            if (!_isOpen) CreateFigure();
            _geometryContext!.QuadraticBezierTo(start, end);
            _currentPoint = end;
        }

        private void AddSmoothCubicBezierCurve(ref ReadOnlySpan<char> span, bool relative)
        {
            ThrowIfDisposed();
            var point2 = relative ? ReadRelativePoint(ref span, _currentPoint) : ReadPoint(ref span);
            span = ReadSeparator(span);
            var end = relative ? ReadRelativePoint(ref span, _currentPoint) : ReadPoint(ref span);
            if (_previousControlPoint != null)
                _previousControlPoint = MirrorControlPoint(_previousControlPoint.Value, _currentPoint);
            if (!_isOpen) CreateFigure();
            _geometryContext!.CubicBezierTo(_previousControlPoint ?? _currentPoint, point2, end);
            _previousControlPoint = point2;
            _currentPoint = end;
        }

        private void AddSmoothQuadraticBezierCurve(ref ReadOnlySpan<char> span, bool relative)
        {
            ThrowIfDisposed();
            var end = relative ? ReadRelativePoint(ref span, _currentPoint) : ReadPoint(ref span);
            if (_previousControlPoint != null)
                _previousControlPoint = MirrorControlPoint(_previousControlPoint.Value, _currentPoint);
            if (!_isOpen) CreateFigure();
            _geometryContext!.QuadraticBezierTo(_previousControlPoint ?? _currentPoint, end);
            _currentPoint = end;
        }

        private void AddArc(ref ReadOnlySpan<char> span, bool relative)
        {
            ThrowIfDisposed();
            var size = ReadSize(ref span);
            span = ReadSeparator(span);
            var rotationAngle = ReadDouble(ref span);
            span = ReadSeparator(span);
            var isLargeArc = ReadBool(ref span);
            span = ReadSeparator(span);
            var sweepDirection = ReadBool(ref span) ? SweepDirection.Clockwise : SweepDirection.CounterClockwise;
            span = ReadSeparator(span);
            var end = relative ? ReadRelativePoint(ref span, _currentPoint) : ReadPoint(ref span);
            if (!_isOpen) CreateFigure();
            _geometryContext!.ArcTo(end, size, rotationAngle, isLargeArc, sweepDirection);
            _currentPoint = end;
            _previousControlPoint = null;
        }

        private static bool PeekArgument(ReadOnlySpan<char> span)
        {
            span = SkipWhitespace(span);
            return !span.IsEmpty && (span[0] == ',' || span[0] == '-' || span[0] == '+' || span[0] == '.' || char.IsDigit(span[0]));
        }

        private static bool ReadArgument(scoped ref ReadOnlySpan<char> remaining, out ReadOnlySpan<char> argument)
        {
            remaining = SkipWhitespace(remaining);
            if (remaining.IsEmpty)
            {
                argument = ReadOnlySpan<char>.Empty;
                return false;
            }
            bool valid = false;
            int i = 0;
            if (remaining[i] == '-' || remaining[i] == '+') i++;
            for (; i < remaining.Length && char.IsNumber(remaining[i]); i++) valid = true;
            if (i < remaining.Length && remaining[i] == '.')
            {
                valid = false;
                i++;
            }
            for (; i < remaining.Length && char.IsNumber(remaining[i]); i++) valid = true;
            if (i < remaining.Length && (remaining[i] == 'E' || remaining[i] == 'e'))
            {
                valid = false;
                i++;
                if (i < remaining.Length && (remaining[i] == '-' || remaining[i] == '+')) i++;
                for (; i < remaining.Length && char.IsNumber(remaining[i]); i++) valid = true;
            }
            if (!valid)
            {
                argument = ReadOnlySpan<char>.Empty;
                return false;
            }
            argument = remaining.Slice(0, i);
            remaining = remaining.Slice(i);
            return true;
        }

        private static ReadOnlySpan<char> ReadSeparator(ReadOnlySpan<char> span)
        {
            span = SkipWhitespace(span);
            if (!span.IsEmpty && span[0] == ',') span = span.Slice(1);
            return span;
        }

        private static ReadOnlySpan<char> SkipWhitespace(ReadOnlySpan<char> span)
        {
            int i = 0;
            for (; i < span.Length && char.IsWhiteSpace(span[i]); i++) ;
            return span.Slice(i);
        }

        private static bool ReadBool(ref ReadOnlySpan<char> span)
        {
            span = SkipWhitespace(span);
            if (span.IsEmpty) throw new InvalidDataException("Invalid bool rule.");
            char c = span[0];
            span = span.Slice(1);
            return c switch
            {
                '0' => false,
                '1' => true,
                _ => throw new InvalidDataException("Invalid bool rule")
            };
        }

        private static double ReadDouble(ref ReadOnlySpan<char> span)
        {
            if (!ReadArgument(ref span, out var doubleValue))
                throw new InvalidDataException("Invalid double value");
            return double.Parse(doubleValue.ToString(), CultureInfo.InvariantCulture);
        }

        private static Size ReadSize(ref ReadOnlySpan<char> span)
        {
            double w = ReadDouble(ref span);
            span = ReadSeparator(span);
            double h = ReadDouble(ref span);
            return new Size(w, h);
        }

        private static Point ReadPoint(ref ReadOnlySpan<char> span)
        {
            double x = ReadDouble(ref span);
            span = ReadSeparator(span);
            double y = ReadDouble(ref span);
            return new Point(x, y);
        }

        private static Point ReadRelativePoint(ref ReadOnlySpan<char> span, Point origin)
        {
            double x = ReadDouble(ref span);
            span = ReadSeparator(span);
            double y = ReadDouble(ref span);
            return new Point(origin.X + x, origin.Y + y);
        }

        private static bool ReadCommand(ref ReadOnlySpan<char> span, out Command command, out bool relative)
        {
            span = SkipWhitespace(span);
            if (span.IsEmpty)
            {
                command = default;
                relative = false;
                return false;
            }
            char c = span[0];
            var upper = char.ToUpperInvariant(c);
            if (!s_commands.TryGetValue(upper, out command))
                throw new InvalidDataException($"Invalid command: '{c}'");
            relative = c != upper;
            span = span.Slice(1);
            return true;
        }
    }
}

namespace Avalonia.Media.Immutable
{
    public partial class ImmutableRadialGradientBrush
    {
        public ImmutableRadialGradientBrush(RadialGradientBrush source)
            : base(source)
        {
            Center = source.Center;
            GradientOrigin = source.GradientOrigin;
            RadiusX = source.RadiusX;
            RadiusY = source.RadiusY;
        }

        public ImmutableRadialGradientBrush(
            IReadOnlyList<ImmutableGradientStop> gradientStops,
            double opacity = 1d,
            ImmutableTransform? transform = null,
            RelativePoint? transformOrigin = default,
            GradientSpreadMethod spreadMethod = GradientSpreadMethod.Pad,
            RelativePoint? center = default,
            RelativePoint? gradientOrigin = default,
            double radius = 0.5d)
            : base(gradientStops, opacity, transform, transformOrigin, spreadMethod)
        {
            Center = center ?? RelativePoint.Center;
            GradientOrigin = gradientOrigin ?? RelativePoint.Center;
            RadiusX = new RelativeScalar(radius, RelativeUnit.Relative);
            RadiusY = new RelativeScalar(radius, RelativeUnit.Relative);
        }

        public ImmutableRadialGradientBrush(
            IReadOnlyList<ImmutableGradientStop> gradientStops,
            double opacity = 1d,
            ImmutableTransform? transform = null,
            RelativePoint? transformOrigin = default,
            GradientSpreadMethod spreadMethod = GradientSpreadMethod.Pad,
            RelativePoint? center = default,
            RelativePoint? gradientOrigin = default,
            RelativeScalar? radiusX = default,
            RelativeScalar? radiusY = default)
            : base(gradientStops, opacity, transform, transformOrigin, spreadMethod)
        {
            Center = center ?? RelativePoint.Center;
            GradientOrigin = gradientOrigin ?? RelativePoint.Center;
            RadiusX = radiusX ?? RelativeScalar.Middle;
            RadiusY = radiusY ?? RelativeScalar.Middle;
        }

        public ImmutableRadialGradientBrush(
            IReadOnlyList<ImmutableGradientStop> gradientStops,
            double opacity,
            ImmutableTransform? transform,
            RelativePoint? transformOrigin,
            GradientSpreadMethod spreadMethod,
            RelativePoint? center,
            RelativePoint? gradientOrigin,
            RelativeScalar? radiusX,
            RelativeScalar? radiusY,
            ImmutableTransform? relativeTransform)
            : base(gradientStops, opacity, transform, transformOrigin, spreadMethod, relativeTransform)
        {
            Center = center ?? RelativePoint.Center;
            GradientOrigin = gradientOrigin ?? RelativePoint.Center;
            RadiusX = radiusX ?? RelativeScalar.Middle;
            RadiusY = radiusY ?? RelativeScalar.Middle;
        }

        protected internal ImmutableRadialGradientBrush() : base((GradientBrush?)null) { }

        public RelativePoint Center { get; }
        public RelativePoint GradientOrigin { get; }
        public RelativeScalar RadiusX { get; }
        public RelativeScalar RadiusY { get; }
    }
}

namespace Avalonia.Visuals.Platform
{
    public partial class PathGeometryContext
    {
        private readonly Media.PathGeometry? _pathGeometry;
        private Media.PathFigure? _currentFigure;

        public PathGeometryContext(Media.PathGeometry pathGeometry)
        {
            _pathGeometry = pathGeometry ?? throw new ArgumentNullException(nameof(pathGeometry));
        }

        protected internal PathGeometryContext() { }

        public void BeginFigure(Point startPoint, bool isFilled)
        {
            _currentFigure = new Media.PathFigure
            {
                StartPoint = startPoint,
                IsFilled = isFilled,
                IsClosed = false
            };
            if (_pathGeometry != null)
            {
                _pathGeometry.Figures ??= new Media.PathFigures();
                _pathGeometry.Figures.Add(_currentFigure);
            }
        }

        public void LineTo(Point point, bool isStroked = true)
        {
            _currentFigure?.Segments?.Add(new Media.LineSegment { Point = point, IsStroked = isStroked });
        }

        public void CubicBezierTo(Point controlPoint1, Point controlPoint2, Point endPoint, bool isStroked = true)
        {
            _currentFigure?.Segments?.Add(new Media.BezierSegment
            {
                Point1 = controlPoint1,
                Point2 = controlPoint2,
                Point3 = endPoint,
                IsStroked = isStroked
            });
        }

        public void QuadraticBezierTo(Point controlPoint, Point endPoint, bool isStroked = true)
        {
            _currentFigure?.Segments?.Add(new Media.QuadraticBezierSegment
            {
                Point1 = controlPoint,
                Point2 = endPoint,
                IsStroked = isStroked
            });
        }

        public void ArcTo(Point point, Size size, double rotationAngle, bool isLargeArc, Media.SweepDirection sweepDirection, bool isStroked = true)
        {
            _currentFigure?.Segments?.Add(new Media.ArcSegment
            {
                Point = point,
                Size = size,
                RotationAngle = rotationAngle,
                IsLargeArc = isLargeArc,
                SweepDirection = sweepDirection,
                IsStroked = isStroked
            });
        }

        public void EndFigure(bool isClosed)
        {
            if (_currentFigure != null)
            {
                _currentFigure.IsClosed = isClosed;
                _currentFigure = null;
            }
        }

        public void SetFillRule(Media.FillRule fillRule)
        {
            if (_pathGeometry != null) _pathGeometry.FillRule = fillRule;
        }

        public void Dispose() { }
    }
}
