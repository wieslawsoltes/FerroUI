#nullable enable
// The values properties refuse. Which ones a property refuses is recorded from Avalonia (`refuses` in model/avalonia-properties.json).
using System;
using System.Runtime.CompilerServices;

namespace Avalonia
{
    [Flags]
    internal enum FerroLimits
    {
        NaN = 1,
        Infinite = 2,
        Negative = 4,
        Zero = 8,
        Undefined = 16,
    }

    internal static class FerroLimit
    {
        /// <summary>Checks a number, a thickness, a time or a name of an enum.</summary>
        internal static Func<T, bool> Of<T>(FerroLimits refused, double most = double.PositiveInfinity)
        {
            if (typeof(T).IsEnum) return static value => Enum.IsDefined(typeof(T), value!);
            return value =>
            {
                if (typeof(T) == typeof(double)) return Takes(Unsafe.As<T, double>(ref value), refused, most);
                if (typeof(T) == typeof(int)) return Takes(Unsafe.As<T, int>(ref value), refused, most);
                if (typeof(T) == typeof(TimeSpan)) return Takes(Unsafe.As<T, TimeSpan>(ref value).TotalSeconds, refused, most);
                if (typeof(T) != typeof(Thickness)) return true;
                var sides = Unsafe.As<T, Thickness>(ref value);
                return Takes(sides.Left, refused, most) && Takes(sides.Top, refused, most) && Takes(sides.Right, refused, most) && Takes(sides.Bottom, refused, most);
            };
        }

        private static bool Takes(double value, FerroLimits refused, double most)
        {
            if (value > 0 && value <= double.MaxValue) return value <= most;
            if (value == 0) return (refused & FerroLimits.Zero) == 0;
            if (double.IsNaN(value)) return (refused & FerroLimits.NaN) == 0;
            var limits = double.IsNegativeInfinity(value) ? FerroLimits.Negative | FerroLimits.Infinite : value < 0 ? FerroLimits.Negative : FerroLimits.Infinite;
            return (refused & limits) == 0;
        }
    }
}
