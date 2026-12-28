using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using Avalonia;
using Avalonia.Animation;
using Avalonia.Controls;
using Avalonia.Media;
using Avalonia.Media.TextFormatting.Unicode;
using Avalonia.Media.Transformation;
using FerroUI.Avalonia.Interop;

namespace FerroUI.Avalonia.Tests;

internal static partial class Program
{
    /// <summary>The functions of FerroUI whose bodies .NET has in place of a call, for structs that keep their fields to themselves (<c>computed.txt</c>, which the generator writes): each member and the
    /// function of the library are asked the same, and what one of them refuses, the other one refuses with the same kind of exception and the same text.</summary>
    private static unsafe void TestComputed()
    {
        nint library = Ferro;
        var asked = new SortedSet<string>(StringComparer.Ordinal);
        var others = new List<string>();
        int questions = 0;

        double[] numbers = [0, -0.0, 1, 0.5, 12.25, 1e300, double.Epsilon, double.MaxValue, -1, -double.Epsilon, double.PositiveInfinity, double.NegativeInfinity, double.NaN];
        ulong[] counts = [0, 1, 7, int.MaxValue, ulong.MaxValue];

        // Lengths and sizes, with each kind of unit and a number that is none.
        foreach (var number in numbers)
        {
            Same("ferro_grid_length_from_pixels_by_value", $"{number}", () => new GridLength(number), f => Made<GridLength>(r => ((delegate* unmanaged<double, void*, int>)f)(number, (void*)r)));
            Same("ferro_flex_basis_absolute_by_value", $"{number}", () => new FlexBasis(number), f => Made<FlexBasis>(r => ((delegate* unmanaged<double, void*, int>)f)(number, (void*)r)));
            for (int unit = -1; unit <= 3; unit++)
            {
                int type = unit;
                Same("ferro_grid_length_new_by_value", $"{number}, {type}", () => new GridLength(number, (GridUnitType)type), f => Made<GridLength>(r => ((delegate* unmanaged<double, int, void*, int>)f)(number, type, (void*)r)));
            }
            foreach (var other in numbers)
                Same("ferro_acrylic_platform_compensation_levels_new_by_value", $"{number}, {other}", () => new AcrylicPlatformCompensationLevels(number, other, 0.25),
                    f => Made<AcrylicPlatformCompensationLevels>(r => ((delegate* unmanaged<double, double, double, void*, int>)f)(number, other, 0.25, (void*)r)));
        }
        GridLength[] lengths = [default, GridLength.Auto, GridLength.Star, .. from number in numbers[..8] from type in Enum.GetValues<GridUnitType>() select new GridLength(number, type)];
        Of<GridLength, int>("ferro_grid_length_grid_unit_type_by_value", lengths, static one => one.GridUnitType);
        Of<GridLength, byte>("ferro_grid_length_is_absolute_by_value", lengths, static one => one.IsAbsolute);
        Of<GridLength, byte>("ferro_grid_length_is_auto_by_value", lengths, static one => one.IsAuto);
        Of<GridLength, byte>("ferro_grid_length_is_star_by_value", lengths, static one => one.IsStar);

        Constant("ferro_flex_basis_auto_by_value", static () => FlexBasis.Auto);
        FlexBasis[] sizes = [default, FlexBasis.Auto, FlexBasis.Parse("25%"), .. numbers[..8].Select(static number => new FlexBasis(number))];
        Of<FlexBasis, byte>("ferro_flex_basis_is_absolute_by_value", sizes, static one => one.IsAbsolute);
        Of<FlexBasis, byte>("ferro_flex_basis_is_auto_by_value", sizes, static one => one.IsAuto);
        Of<FlexBasis, byte>("ferro_flex_basis_is_relative_by_value", sizes, static one => one.IsRelative);

        // How often an animation runs.
        foreach (var count in counts)
        {
            Same("ferro_iteration_count_new_by_value", $"{count}", () => new IterationCount(count), f => Made<IterationCount>(r => ((delegate* unmanaged<ulong, void*, int>)f)(count, (void*)r)));
            for (int kind = -1; kind <= 2; kind++)
            {
                int type = kind;
                Same("ferro_iteration_count_with_type_by_value", $"{count}, {type}", () => new IterationCount(count, (IterationType)type), f => Made<IterationCount>(r => ((delegate* unmanaged<ulong, int, void*, int>)f)(count, type, (void*)r)));
            }
        }
        Constant("ferro_iteration_count_infinite_by_value", static () => IterationCount.Infinite);
        IterationCount[] iterations = [default, IterationCount.Infinite, .. counts.Select(static count => new IterationCount(count))];
        Of<IterationCount, int>("ferro_iteration_count_repeat_type_by_value", iterations, static one => one.RepeatType);

        // Characters and transforms.
        Constant("ferro_codepoint_replacement_codepoint_by_value", static () => Codepoint.ReplacementCodepoint);
        Codepoint[] characters = [.. new uint[] { 0, 0xA, 0xB, 0xC, 0xD, 0x20, 0x41, 0x85, 0x2028, 0x2029, 0x4E00, 0xFFFD, 0x1F600, 0x10FFFF, uint.MaxValue }.Select(static value => new Codepoint(value))];
        foreach (var character in characters)
            foreach (var (from, to) in new[] { (0x20u, 0x4E00u), (0u, uint.MaxValue), (0x4E00u, 0x20u), (0xFFFDu, 0xFFFDu) })
                Same("ferro_codepoint_is_in_range_inclusive_by_value", $"{character.Value}, {from}, {to}", () => Codepoint.IsInRangeInclusive(character, from, to),
                    f => { byte inside; return ((delegate* unmanaged<Codepoint, uint, uint, byte*, int>)f)(character, from, to, &inside) is var status && status == 0 ? inside : Refused(status); });
        foreach (var segment in new[] { new UnicodeRangeSegment(0x20, 0x7F), new UnicodeRangeSegment(int.MinValue, int.MaxValue), new UnicodeRangeSegment(5, 3) })
            foreach (int value in new[] { int.MinValue, -1, 0, 4, 0x1F, 0x20, 0x7F, 0x80, int.MaxValue })
                Same("ferro_unicode_range_segment_is_in_range_by_value", $"{Text(segment)}, {value}", () => segment.IsInRange(value),
                    f => { var self = segment; byte inside; return ((delegate* unmanaged<void*, int, byte*, int>)f)(&self, value, &inside) is var status && status == 0 ? inside : Refused(status); });
        var operation = new TransformOperation();
        TransformOperation[] operations = [operation, .. TransformOperations.Parse("translate(10px, 5px) rotate(90deg) scale(2) skew(4deg, 5deg) matrix(1, 0, 0, 1, 0, 0)").Operations,
            .. numbers.SelectMany(number => new[] { new Matrix(number, 0, 0, 1, 0, 0), new Matrix(1, number, 0, 1, 0, 0), new Matrix(1, 0, 0, number, 0, 0), new Matrix(1, 0, 0, 1, 0, number), new Matrix(1, 0, 0, 0, 1, 0, 0, 0, number) }).Select(matrix => operation with { Matrix = matrix })];
        Of<TransformOperation, byte>("ferro_transform_operation_is_identity_by_value", operations, static one => one.IsIdentity);

        Assert(others.Count == 0, $"{others.Count} of {questions} answers differ from those of the library: {string.Join("; ", others.Take(12))}");
        string[] bodies;
        using (var stream = Assembly.GetExecutingAssembly().GetManifestResourceStream("computed.txt")!)
        using (var reader = new StreamReader(stream)) bodies = reader.ReadToEnd().Split('\n').Where(static line => line.StartsWith("ferro_", StringComparison.Ordinal)).ToArray();
        Assert(bodies.SequenceEqual(asked), $"each body is asked: without a question {string.Join(", ", bodies.Except(asked))}; no body of .NET any more {string.Join(", ", asked.Except(bodies))}");
        // The words of a refusal are those of FerroUI, and its kind is that of the official packages.
        Assert(Said(() => new GridLength(-1)) == "ArgumentException: Invalid value" && Said(() => new GridLength(double.NaN, GridUnitType.Star)) == "ArgumentException: Invalid value", $"a length below 0, got {Said(() => new GridLength(-1))}");

        void Constant<T>(string function, Func<T> here) where T : unmanaged => Same(function, "", () => here(), f => Made<T>(r => ((delegate* unmanaged<void*, int>)f)((void*)r)));

        void Of<S, T>(string function, S[] all, Func<S, object> here) where S : unmanaged where T : unmanaged
        {
            foreach (var one in all) Same(function, Text(one), () => here(one), f => Made<T>(r => { var self = one; return ((delegate* unmanaged<void*, void*, int>)f)(&self, (void*)r); }));
        }

        void Same(string function, string question, Func<object> here, Func<nint, object> there)
        {
            asked.Add(function);
            questions++;
            string ours = Said(here), theirs = Text(there(NativeLibrary.GetExport(library, function)));
            if (ours != theirs) others.Add($"{function}({question}): {ours} here, {theirs} there");
        }

        static object Made<T>(Func<nint, int> call) where T : unmanaged
        {
            T made = default;
            int status = call((nint)(&made));
            return status == 0 ? made : Refused(status);
        }

        static object Refused(int status) => FerroNative.Failure(status)!;

        static string Said(Func<object> here)
        {
            try { return Text(here()); }
            catch (Exception e) { return Text(e); }
        }

        // The numbers of a struct, not its text, which may be the same for two of them.
        static string Text(object value) => value switch
        {
            Exception e => $"{e.GetType().Name}: {e.Message}",
            bool whether => whether ? "1" : "0",
            double number => double.IsNaN(number) ? "NaN" : BitConverter.DoubleToInt64Bits(number).ToString("x", CultureInfo.InvariantCulture),
            Enum member => Convert.ToInt64(member, CultureInfo.InvariantCulture).ToString(CultureInfo.InvariantCulture),
            IFormattable number when value.GetType().IsPrimitive => number.ToString(null, CultureInfo.InvariantCulture),
            _ => string.Join(" ", value.GetType().GetFields(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance).Select(field => Text(field.GetValue(value)!))),
        };
    }
}
