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
using FerroUI.Avalonia.Interop;
using FerroAbi = FerroUI.Abi.Avalonia_Base.FerroAbi;

namespace Avalonia.Media
{

    /// <summary>Gives a geometry context what FerroUI reads in the data of a path.</summary>
    public partial class PathMarkupParser
    {
        private IGeometryContext? _context;

        public PathMarkupParser(IGeometryContext geometryContext) => _context = geometryContext ?? throw new ArgumentNullException(nameof(geometryContext));
        protected internal PathMarkupParser() { }
        void IDisposable.Dispose() => Dispose(true);
        protected virtual void Dispose(bool disposing) => _context = null;

        public unsafe void Parse(string pathData)
        {
            var context = _context ?? throw new ObjectDisposedException(nameof(PathMarkupParser));
            FerroSlice numbers;
            fixed (byte* text = FerroBound.Utf8(pathData, stackalloc byte[512], out long length))
                if (FerroAbi.ferro_path_command_numbers_view(text, length, &numbers) != 0) throw new InvalidDataException($"The path '{pathData}' can not be read.");
            try
            {
                for (double* n = numbers.As<double>(), end = n + numbers.Count; n < end;)
                {
                    Point At(double* at) => new(at[0], at[1]);
                    switch (*n++)
                    {
                        case 0: context.BeginFigure(At(n), n[2] != 0); n += 3; break;
                        case 1: context.LineTo(At(n), n[2] != 0); n += 3; break;
                        case 2: context.CubicBezierTo(At(n), At(n + 2), At(n + 4), n[6] != 0); n += 7; break;
                        case 3: context.QuadraticBezierTo(At(n), At(n + 2), n[4] != 0); n += 5; break;
                        case 4: context.ArcTo(At(n), new Size(n[2], n[3]), n[4], n[5] != 0, n[6] != 0 ? SweepDirection.Clockwise : SweepDirection.CounterClockwise, n[7] != 0); n += 8; break;
                        case 6: context.EndFigure(*n++ != 0); break;
                        default: context.SetFillRule((FillRule)(int)*n++); break;
                    }
                }
            }
            finally { numbers.Dispose(); }
        }
    }
}

namespace Avalonia.Media.Immutable
{
    public partial class ImmutableRadialGradientBrush
    {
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

        protected internal ImmutableRadialGradientBrush() : base((GradientBrush?)null) { }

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
