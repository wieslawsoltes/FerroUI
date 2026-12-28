using System;
using System.Linq;
using System.Reflection;
using Avalonia.Media;

namespace FerroUI.Avalonia.Tests;

/// <summary>What a program finds in the class of the known colors. It uses nothing but the public API, so the official packages can say what is expected.</summary>
internal static class ColorTrace
{
    private static PropertyInfo[] Known(Type type) => [.. type.GetProperties(BindingFlags.Public | BindingFlags.Static).OrderBy(static one => one.Name, StringComparer.Ordinal)];

    /// <summary>Every property and its color.</summary>
    internal static string Values() => string.Join(" ", Known(typeof(Colors)).Select(static one => $"{one.Name}={((Color)one.GetValue(null)!).ToUInt32():X8}"));

    /// <summary>The same of the brushes.</summary>
    internal static string OfBrushes() => string.Join(" ", Known(typeof(Brushes)).Select(static one => $"{one.Name}={((ISolidColorBrush)one.GetValue(null)!).Color.ToUInt32():X8}"));

    /// <summary>What is not as for the others: a property that is no color or can be set, a name that gives another color, and a color that says another name.</summary>
    internal static string Others() => string.Join(" ", Known(typeof(Colors)).Select(static one =>
        one.PropertyType != typeof(Color) || one.CanWrite ? one.Name + "!" : one.GetValue(null) is Color color && Color.Parse(one.Name) == color ? color.ToString() == one.Name ? null : $"{one.Name}:{color}" : one.Name + "?").OfType<string>());
}
