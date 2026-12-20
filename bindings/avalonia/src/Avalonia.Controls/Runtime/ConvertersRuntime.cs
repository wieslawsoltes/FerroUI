#nullable enable
// What the styles of the controls convert their values with. A converter has no state: it is called with values of .NET and
// returns one.
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Shapes;
using Avalonia.Data;
using Avalonia.Input;
using Avalonia.Media;
using Avalonia.Utilities;

namespace Avalonia.Controls.Converters
{
    public partial class BorderGapMaskConverter
    {
        public object? Convert(IList<object?> values, Type targetType, object? parameter, CultureInfo culture)
        {
            if (values is not [double header, double width, double height] || Number(parameter) is not { } line) return AvaloniaProperty.UnsetValue;
            if (width == 0 || height == 0) return null;
            // The frame without the half of its top the header covers.
            var grid = new Grid
            {
                Width = width, Height = height,
                ColumnDefinitions = { new(new GridLength(line)), new(new GridLength(header)), new(GridLength.Star) },
                RowDefinitions = { new(new GridLength(height / 2)), new(GridLength.Star) },
            };
            foreach (var (row, column, rows) in new[] { (0, 0, 2), (1, 1, 1), (0, 2, 2) })
            {
                var part = new Rectangle { Fill = Brushes.Black };
                Grid.SetRow(part, row);
                Grid.SetColumn(part, column);
                Grid.SetRowSpan(part, rows);
                grid.Children.Add(part);
            }
            return new VisualBrush(grid);
        }

        /// <summary>The number a style gives a converter, as itself or as text.</summary>
        internal static double? Number(object? parameter) => parameter switch
        {
            double number => number,
            string text => double.Parse(text, NumberFormatInfo.InvariantInfo),
            _ => null,
        };
    }

    public partial class CornerRadiusFilterConverter
    {
        public CornerRadiusFilterConverter() => Scale = 1;

        public object? Convert(object? value, Type targetType, object? parameter, CultureInfo culture)
        {
            if (value is not CornerRadius radius) return value;
            double Of(Corners corner, double size) => (Filter & corner) == corner ? size * Scale : 0;
            return new CornerRadius(Of(Corners.TopLeft, radius.TopLeft), Of(Corners.TopRight, radius.TopRight), Of(Corners.BottomRight, radius.BottomRight), Of(Corners.BottomLeft, radius.BottomLeft));
        }

        public object? ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture) => throw new NotImplementedException();
    }

    public partial class CornerRadiusToDoubleConverter
    {
        public object? Convert(object? value, Type targetType, object? parameter, CultureInfo culture) => value is not CornerRadius radius ? AvaloniaProperty.UnsetValue : Corner switch
        {
            Corners.TopLeft => radius.TopLeft,
            Corners.TopRight => radius.TopRight,
            Corners.BottomRight => radius.BottomRight,
            Corners.BottomLeft => radius.BottomLeft,
            _ => 0.0,
        };

        public object? ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture) => throw new NotImplementedException();
    }

    public partial class EnumToBoolConverter
    {
        public object? Convert(object? value, Type targetType, object? parameter, CultureInfo culture) => Equals(value, parameter);
        public object? ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture) => value is true ? parameter : BindingOperations.DoNothing;
    }

    public partial class MarginMultiplierConverter
    {
        public object? Convert(object? value, Type targetType, object? parameter, CultureInfo culture)
        {
            var depth = value switch { int level => new Thickness(level), Thickness sides => sides, _ => default };
            return new Thickness(Left ? Indent * depth.Left : 0, Top ? Indent * depth.Top : 0, Right ? Indent * depth.Right : 0, Bottom ? Indent * depth.Bottom : 0);
        }

        public object? ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture) => throw new NotImplementedException();
    }

    public partial class MenuScrollingVisibilityConverter
    {
        public object? Convert(IList<object?> values, Type targetType, object? parameter, CultureInfo culture)
        {
            if (parameter is null || values is not [ScrollBarVisibility visibility, double offset, double extent, double viewport]) return AvaloniaProperty.UnsetValue;
            if (visibility != ScrollBarVisibility.Auto) return visibility == ScrollBarVisibility.Visible;
            if (MathUtilities.AreClose(extent, viewport)) return false;
            if (BorderGapMaskConverter.Number(parameter) is not { } end) return AvaloniaProperty.UnsetValue;
            return !MathUtilities.AreClose(Math.Clamp(offset * 100 / (extent - viewport), 0, 100), end);
        }
    }

    public partial class PlatformKeyGestureConverter
    {
        public object? Convert(object? value, Type targetType, object? parameter, CultureInfo culture) => value switch
        {
            null => null,
            KeyGesture gesture when targetType == typeof(string) => ToPlatformString(gesture),
            _ => throw new NotSupportedException(),
        };

        public object? ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture) => throw new NotImplementedException();
        public static string ToPlatformString(KeyGesture gesture) => gesture.ToString("p", null);
    }

    public partial class StringFormatConverter
    {
        public object? Convert(IList<object?> values, Type targetType, object? parameter, CultureInfo culture)
        {
            if (values[0] is not string format) return AvaloniaProperty.UnsetValue;
            try
            {
                return string.Format(format, values.Skip(1).ToArray());
            }
            catch
            {
                return AvaloniaProperty.UnsetValue;
            }
        }
    }

    public partial class TreeViewItemIndentConverter
    {
        public object? Convert(IList<object?> values, Type targetType, object? parameter, CultureInfo culture)
            => values is [int level, double indent, ..] ? new Thickness(indent * level, 0, 0, 0) : new Thickness(0);
    }
}
