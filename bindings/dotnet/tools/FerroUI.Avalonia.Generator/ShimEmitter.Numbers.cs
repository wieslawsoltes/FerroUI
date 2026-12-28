using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;

namespace FerroUI.Avalonia.Generator;

/// <summary>Classes whose members are numbers of an enumeration of FerroUI (<c>numbered</c> in <c>bind.json</c>), as those of a selection. The member with the
/// name of a number is that number: the class reads it with <c>Ask</c>, and changes it with <c>Do</c>.</summary>
internal sealed partial class ShimEmitter
{
    /// <summary>The body of a method, or of an accessor of the property <paramref name="property"/>. Null where no number has its name, or what it takes is no number.</summary>
    private string? Numbered(Type owner, MethodInfo m, string? property = null)
    {
        if (!_table.Numbered.TryGetValue(owner.FullName ?? "", out var numbers)) return null;
        bool isSetter = property != null && m.ReturnType.FullName == "System.Void";
        var name = isSetter ? "Set" + property : property ?? m.Name;
        if (!_table.Numbers[numbers].Contains(name)) return null;
        var arguments = m.GetParameters().Select(static p => (Name: Esc(p.Name ?? "value"), p.ParameterType.FullName)).ToArray();
        if (arguments.Length > 2 || arguments.Any(static p => p.FullName is not ("System.Int32" or "System.Boolean"))) return null;
        var given = string.Join(", ", (string[])[$"global::FerroUI.Avalonia.Interop.{numbers}.{name}", .. arguments.Select(static p => p.FullName == "System.Boolean" ? $"{p.Name} ? 1 : 0" : p.Name)]);
        return m.ReturnType.FullName switch
        {
            "System.Void" => $"=> Do({given});",
            "System.Boolean" => $"=> Ask({given}) != 0;",
            "System.Int32" => $"=> Ask({given});",
            _ => null,
        };
    }

    /// <summary>A property both accessors of which are numbers.</summary>
    private bool IsNumbered(Type owner, PropertyInfo p, MethodInfo? getter, MethodInfo? setter, out string read, out string write)
    {
        (read, write) = (getter is null ? "" : Numbered(owner, getter, p.Name) ?? "", setter is null ? "" : Numbered(owner, setter, p.Name) ?? "");
        return read + write != "" && (getter is null) == (read == "") && (setter is null) == (write == "");
    }
}
