// The arithmetic the original tests check or count with, of which the packages have what they use themselves.
using System;

namespace Avalonia.Utilities
{
    internal static class MathCompat
    {
        private const double DoubleEpsilon = 2.2204460492503131e-016;
        private const float FloatEpsilon = 1.192092896e-07F;

        private static bool AreClose(float value1, float value2)
            => value1 == value2 || Math.Abs(value1 - value2) < (Math.Abs(value1) + Math.Abs(value2) + 10.0f) * FloatEpsilon;

        extension(MathUtilities)
        {
            public static double Deg2Rad(double angle) => angle * (Math.PI / 180d);
            public static bool IsOne(double value) => Math.Abs(value - 1.0) < 10.0 * DoubleEpsilon;
            public static bool IsOne(float value) => Math.Abs(value - 1.0f) < 10.0f * FloatEpsilon;
            public static bool LessThan(double value1, double value2) => value1 < value2 && !MathUtilities.AreClose(value1, value2);
            public static bool LessThan(float value1, float value2) => value1 < value2 && !AreClose(value1, value2);
            public static bool GreaterThan(double value1, double value2) => value1 > value2 && !MathUtilities.AreClose(value1, value2);
            public static bool GreaterThan(float value1, float value2) => value1 > value2 && !AreClose(value1, value2);
            public static bool LessThanOrClose(double value1, double value2) => value1 < value2 || MathUtilities.AreClose(value1, value2);
            public static bool LessThanOrClose(float value1, float value2) => value1 < value2 || AreClose(value1, value2);
            public static bool GreaterThanOrClose(double value1, double value2) => value1 > value2 || MathUtilities.AreClose(value1, value2);
            public static bool GreaterThanOrClose(float value1, float value2) => value1 > value2 || AreClose(value1, value2);
        }
    }
}
