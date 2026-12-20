#nullable enable
using System;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.Globalization;
using System.IO;
using System.Linq;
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
