using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Text.RegularExpressions;

namespace FerroUI.Avalonia.Generator;

/// <summary>Classes that are made of functions of an application (<c>fitted</c>): a constructor takes them with the types it knows, and gives them to
/// another one that has a function of any object in their place.</summary>
internal sealed partial class ShimEmitter
{
    /// <summary>The other constructor one goes on to: of the class above it, or of its own class. It has all that is given, by the names.</summary>
    private string? Fitted(Type owner, ConstructorInfo c)
    {
        if (!_table.Fitted.TryGetValue(owner.FullName ?? "", out var asks)) return null;
        var given = c.GetParameters();
        foreach (var (word, of) in new[] { ("base", owner.BaseType!), ("this", owner) })
            foreach (var other in of.GetConstructors(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance).Where(other => other != c && (other.IsPublic || other.IsFamily || other.IsFamilyOrAssembly)))
            {
                var used = new HashSet<string>(StringComparer.Ordinal);
                var values = other.GetParameters().Select(p => Fit(p, given, asks, used)).ToArray();
                if (values.All(static value => value != null) && given.All(p => used.Contains(p.Name!))) return $" : {word}({string.Join(", ", values)}) {{ }}";
            }
        return null;
    }

    /// <summary>What a parameter gets: the argument of its name, a function that calls that one with its own types, or the question whether an object is one
    /// of the class, which comes before any function that answers it for those that are.</summary>
    private string? Fit(ParameterInfo p, ParameterInfo[] given, string asks, HashSet<string> used)
    {
        var own = given.FirstOrDefault(one => one.Name == p.Name);
        if (own != null && FormatType(own.ParameterType) == FormatType(p.ParameterType)) return used.Add(own.Name!) ? Esc(own.Name!) : null;
        if (p.ParameterType.GetMethod("Invoke") is not { } asked) return null;
        var taken = asked.GetParameters();
        bool isQuestion = asked.ReturnType.FullName == "System.Boolean" && taken.Length == 1;
        if (own is null)
        {
            if (!isQuestion) return null;
            foreach (var named in given.Where(one => Regex.IsMatch(asks, $@"\b{one.Name}\b"))) used.Add(named.Name!);
            return $"it => {string.Format(System.Globalization.CultureInfo.InvariantCulture, asks, "it")}";
        }
        if (own.ParameterType.GetMethod("Invoke")?.GetParameters() is not { } known || known.Length > taken.Length) return null;
        used.Add(own.Name!);
        var call = $"{Esc(own.Name!)}({string.Join(", ", known.Select((one, i) => FormatType(one.ParameterType) == FormatType(taken[i].ParameterType) ? $"given{i}" : $"({FormatType(one.ParameterType)})given{i}!"))})";
        return $"({string.Join(", ", taken.Select(static (_, i) => $"given{i}"))}) => {(isQuestion ? string.Format(System.Globalization.CultureInfo.InvariantCulture, asks, "given0") + " && " : "")}{call}";
    }
}
