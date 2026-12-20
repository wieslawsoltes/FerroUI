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
}

namespace Avalonia.Visuals.Platform
{
}
