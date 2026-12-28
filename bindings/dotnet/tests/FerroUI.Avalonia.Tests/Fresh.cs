using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Reflection;

/// <summary>What the public properties give of a new object of each public class that a program can make. It uses nothing but reflection, so the generator reads the official packages
/// with it too (<c>--facts</c>): their answers are in <c>fresh.json</c>.</summary>
internal static class Fresh
{
    /// <summary>The packages whose classes a program uses. Those of a platform are not on each machine.</summary>
    public static readonly string[] Packages =
        ["Avalonia.Base", "Avalonia.Controls", "Avalonia.Controls.ColorPicker", "Avalonia.Dialogs", "Avalonia.Markup", "Avalonia.Markup.Xaml", "Avalonia.Themes.Fluent", "Avalonia.Themes.Simple"];

    /// <summary>By class, and by property: the value of a simple type as a text, <c>null</c>, the type of an object with the number of what is in a list, or the exception. A class
    /// has only what it answers otherwise than the nearest one above it that is there.</summary>
    public static SortedDictionary<string, SortedDictionary<string, string>> Read(Func<string, Assembly?> load)
    {
        var all = new SortedDictionary<string, SortedDictionary<string, string>>(StringComparer.Ordinal);
        var whole = new Dictionary<Type, SortedDictionary<string, string>>();
        foreach (var type in Packages.SelectMany(name => load(name)?.GetExportedTypes() ?? []).Where(static type => type is { IsClass: true, IsAbstract: false, ContainsGenericParameters: false } && !type.IsSubclassOf(typeof(Delegate)))
            .OrderBy(static type => type.FullName, StringComparer.Ordinal))
        {
            var answers = new SortedDictionary<string, string>(StringComparer.Ordinal);
            object made;
            try
            {
                if (Made(type, 0) is not { } one) continue;
                made = one;
            }
            catch (Exception e)
            {
                answers["new"] = Name(e);
                all[type.FullName!] = answers;
                continue;
            }
            foreach (var property in type.GetProperties(BindingFlags.Public | BindingFlags.Instance).Where(static one => one.GetMethod is { IsPublic: true } && one.GetIndexParameters().Length == 0 && !one.PropertyType.IsByRefLike
                // The number of an object in FerroUI, which no two have the same, and the language of the machine.
                && one.Name is not ("FerroHandle" or "PreferredApplicationLanguage")))
            {
                try { answers[property.Name] = Said(property.GetValue(made)); }
                catch (Exception e) { answers[property.Name] = Name(e); }
            }
            whole[type] = answers;
        }
        foreach (var (type, answers) in whole)
        {
            var above = type.BaseType;
            while (above != null && !whole.ContainsKey(above)) above = above.BaseType;
            all[type.FullName!] = above is null ? answers : new(answers.Where(one => whole[above].GetValueOrDefault(one.Key) != one.Value).ToDictionary(), StringComparer.Ordinal);
        }
        return all;
    }

    private static string Name(Exception e) => $"!{(e is TargetInvocationException { InnerException: { } inner } ? inner : e).GetType().Name}";

    /// <summary>An object by the shortest constructor all of whose values can be made, null where there is none.</summary>
    private static object? Made(Type type, int depth)
    {
        foreach (var constructor in type.GetConstructors().OrderBy(static one => one.GetParameters().Length))
        {
            var given = constructor.GetParameters().Select(one => Given(one, depth)).ToArray();
            if (given.All(static one => one.Has)) return constructor.Invoke([.. given.Select(static one => one.Value)]);
        }
        return null;
    }

    private static (bool Has, object? Value) Given(ParameterInfo parameter, int depth)
    {
        var type = parameter.ParameterType;
        if (parameter.HasDefaultValue && !type.IsValueType) return (true, parameter.DefaultValue);
        if (type == typeof(string)) return (true, "a");
        if (type == typeof(Type)) return (true, typeof(string));
        if (type == typeof(object)) return (true, "a");
        if (type.IsPrimitive && type != typeof(bool) && type != typeof(IntPtr) && type != typeof(UIntPtr)) return (true, Convert.ChangeType(1, type, CultureInfo.InvariantCulture));
        if (type.IsValueType) return (!type.IsByRefLike, type.IsByRefLike ? null : Activator.CreateInstance(type));
        if (depth > 1 || type.IsAbstract || type.IsSubclassOf(typeof(Delegate)) || type.IsArray || type.Namespace?.StartsWith("Avalonia", StringComparison.Ordinal) != true) return default;
        return Made(type, depth + 1) is { } made ? (true, made) : default;
    }

    private static string Said(object? value) => value switch
    {
        null => "null",
        string text => $"\"{text}\"",
        // A date or a time a new object has is that of the moment, or some years from it.
        DateTime date => Said(new DateTimeOffset(date.Ticks, TimeSpan.Zero)),
        DateTimeOffset date when date.Ticks != 0 && date.Year != 9999 => (date.DateTime - DateTime.Now).Duration() < TimeSpan.FromDays(1) ? "now" : $"{date.Year - DateTime.Now.Year} years from now",
        TimeSpan time when (DateTime.Now.TimeOfDay - time).Duration() < TimeSpan.FromSeconds(10) && time != default => "now",
        ValueType => Convert.ToString(value, CultureInfo.InvariantCulture) ?? "",
        ICollection list => $"{Public(value.GetType())} {list.Count}",
        IEnumerable list => $"{Public(value.GetType())} {list.Cast<object?>().Count()}",
        _ => Public(value.GetType()),
    };

    /// <summary>The nearest class a program can name.</summary>
    private static string Public(Type type)
    {
        while (!type.IsVisible) type = type.BaseType!;
        return type.Name;
    }
}
