#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.InteropServices;
using Avalonia.Media.Immutable;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Media
{
    /// <summary>The object a property of .NET has while the one of FerroUI beside it is animated: its value is read there.</summary>
    internal sealed unsafe class ValueInFerro
    {
        public static readonly ValueInFerro Instance = new();

        public static T Read<T>(AvaloniaObject target, AvaloniaProperty property)
        {
            var (handle, id) = (target.FerroHandle, property.FerroPropertyId);
            FerroSharedRing.FlushIfPending();
            var numbers = new DescribedReader(MemoryMarshal.Cast<byte, double>(Imaging.NativeBytes.Of((write, state) => Describe(handle, id, write, state)).ToArray()));
            return numbers.Value() is T typed ? typed : default!;
        }

        private static unsafe int Describe(ulong handle, long id, delegate* unmanaged[Cdecl]<void*, byte*, long, void> write, void* state) => Math.Max(0, FerroImports.Describe(handle, id, write, state));
    }

    /// <summary>Brushes, pens, effects and transforms as numbers (<c>described.rs</c>).</summary>
    internal ref struct DescribedReader(ReadOnlySpan<double> numbers)
    {
        private ReadOnlySpan<double> _rest = numbers;

        private double Next()
        {
            if (_rest.IsEmpty) return 0;
            var next = _rest[0];
            _rest = _rest[1..];
            return next;
        }

        private Color Color() => Media.Color.FromUInt32((uint)Next());
        private RelativePoint Point() => new(Next(), Next(), (RelativeUnit)(int)Next());
        private RelativeScalar Scalar() => new(Next(), (RelativeUnit)(int)Next());
        private Matrix Matrix() => new(Next(), Next(), Next(), Next(), Next(), Next(), Next(), Next(), Next());

        private ImmutableGradientStop[] Stops()
        {
            var stops = new ImmutableGradientStop[(int)Next()];
            for (int i = 0; i < stops.Length; i++) stops[i] = new(Next(), Color());
            return stops;
        }

        private (ImmutableTransform?, RelativePoint?) Transform() => Next() == 0 ? default : (new(Matrix()), Point());

        public object? Value()
        {
            int kind = (int)Next();
            switch (kind)
            {
                case 10: return new ImmutableBlurEffect(Next());
                case 11: return new ImmutableDropShadowEffect(Next(), Next(), Next(), Color(), Next());
                case 20: return new ImmutableTransform(Matrix());
                case 21: return Point();
                case < 1 or > 4: return null;
            }
            var opacity = Next();
            if (kind == 1)
            {
                var color = Color();
                return new ImmutableSolidColorBrush(color, opacity, Transform().Item1);
            }
            var (spread, first) = ((GradientSpreadMethod)(int)Next(), Point());
            if (kind == 4)
            {
                var (angle, around, (turned, origin)) = (Next(), Stops(), Transform());
                return new ImmutableConicGradientBrush(around, opacity, turned, origin, spread, first, angle);
            }
            var second = Point();
            var (x, y) = kind == 3 ? (Scalar(), Scalar()) : default;
            var (stops, (transform, of)) = (Stops(), Transform());
            return kind == 3 ? new ImmutableRadialGradientBrush(stops, opacity, transform, of, spread, first, second, x, y) : new ImmutableLinearGradientBrush(stops, opacity, transform, of, spread, first, second);
        }
    }

    internal static class DescribedWriter
    {
        private static void Add(this List<double> into, RelativePoint at) => into.AddRange([at.Point.X, at.Point.Y, (int)at.Unit]);
        private static void Add(this List<double> into, RelativeScalar at) => into.AddRange([at.Scalar, (int)at.Unit]);

        /// <summary>Adds a brush, none for one with a picture.</summary>
        public static void Add(this List<double> into, IBrush? brush)
        {
            switch (brush)
            {
                case ISolidColorBrush solid: into.AddRange([1, brush.Opacity, solid.Color.ToUInt32()]); break;
                case IGradientBrush gradient:
                    into.AddRange([brush is ILinearGradientBrush ? 2 : brush is IRadialGradientBrush ? 3 : 4, brush.Opacity, (int)gradient.SpreadMethod]);
                    if (brush is ILinearGradientBrush linear) { into.Add(linear.StartPoint); into.Add(linear.EndPoint); }
                    else if (brush is IRadialGradientBrush radial) { into.Add(radial.Center); into.Add(radial.GradientOrigin); into.Add(radial.RadiusX); into.Add(radial.RadiusY); }
                    else if (brush is IConicGradientBrush conic) { into.Add(conic.Center); into.Add(conic.Angle); }
                    into.Add(gradient.GradientStops.Count);
                    foreach (var stop in gradient.GradientStops) into.AddRange([stop.Offset, stop.Color.ToUInt32()]);
                    break;
                default: into.Add(0); return;
            }
            if (brush.Transform is not { } transform) { into.Add(0); return; }
            into.Add(1);
            into.AddRange(MemoryMarshal.Cast<Matrix, double>([transform.Value]));
            into.Add(brush.TransformOrigin);
        }

        public static void Add(this List<double> into, IPen? pen)
        {
            if (pen is null) { into.Add(0); return; }
            var dashes = pen.DashStyle?.Dashes ?? [];
            into.AddRange([30, pen.Thickness, (int)pen.LineCap, (int)pen.LineJoin, pen.MiterLimit, pen.DashStyle?.Offset ?? 0, dashes.Count]);
            into.AddRange(dashes);
            into.Add(pen.Brush);
        }
    }
}
