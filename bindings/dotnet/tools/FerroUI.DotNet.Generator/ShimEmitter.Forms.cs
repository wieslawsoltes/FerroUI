using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Text;

namespace FerroUI.DotNet.Generator;

/// <summary>Members that follow from how they are declared: what raises an event, what is at a place, and the lists FerroUI has for a class.</summary>
internal sealed partial class ShimEmitter
{
    private const string Imports = "global::FerroUI.DotNet.Interop.FerroImports";

    /// <summary>The body of a method that only raises an event of its class: `Raise…()` that of its name, `Request…()` the one that says it is requested.</summary>
    private static string? Raises(Type owner, MethodInfo m)
    {
        if (m.IsStatic || m.ReturnType.FullName != "System.Void" || m.GetParameters().Length > 0) return null;
        var name = m.Name.StartsWith("Raise", StringComparison.Ordinal) ? m.Name["Raise".Length..] : m.Name.StartsWith("Request", StringComparison.Ordinal) ? m.Name["Request".Length..] + "Requested" : "";
        const BindingFlags own = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly;
        return name.Length > 0 && owner.GetEvent(name, own) is { EventHandlerType.FullName: "System.EventHandler" } && owner.GetField(name, own) != null ? $"=> {Esc(name)}?.Invoke(this, global::System.EventArgs.Empty);" : null;
    }

    /// <summary>The body of a static method that finds what is at a point of an element or meets a geometry, all of it or the topmost: one hit test
    /// of FerroUI, which has the rules for the elements that count, so that .NET is asked for a filter of the caller only.</summary>
    private string? AtPlace(MethodInfo m)
    {
        var src = _profile.Source; if (!m.IsStatic || m.IsGenericMethod || m.GetParameters() is not [var of, var place, .. var rest] || !(of.ParameterType.FullName == src.Namespace("Visual") || of.ParameterType.FullName == src.Namespace("Input.IInputElement")) || !(place.ParameterType.FullName == src.Namespace("Point") || place.ParameterType.FullName == src.Namespace("Media.Geometry"))) return null;
        var filter = rest.FirstOrDefault(p => FormatType(p.ParameterType) == $"global::System.Func<global::{src.Namespace("Visual")}, bool>");
        var enabled = rest.FirstOrDefault(static p => p.ParameterType.FullName == "System.Boolean");
        if (rest.Length != (filter is null ? 0 : 1) + (enabled is null ? 0 : 1)) return null;
        bool isAll = m.ReturnType.IsGenericType && m.ReturnType.GetGenericTypeDefinition().FullName == "System.Collections.Generic.IEnumerable`1", isInput = of.ParameterType.IsInterface, isPoint = place.ParameterType.IsValueType;
        var item = isAll ? m.ReturnType.GenericTypeArguments[0] : m.ReturnType;
        if (item.FullName != src.Namespace("Visual") && item.FullName != src.Namespace("Input.IInputElement") && item.FullName != src.Namespace("Media.GeometryHitTestResult")) return null;
        // Which elements count, as the library numbers them.
        var counts = !isInput ? filter is null ? "1" : "0" : enabled is null ? "3" : $"{Esc(enabled.Name!)} ? 3 : 2";
        var refused = string.Concat(new[] { of, isPoint ? null : place, filter }.OfType<ParameterInfo>().Select(p => $"global::System.ArgumentNullException.ThrowIfNull({Esc(p.Name!)}); "));
        var found = $"global::{src.Namespace("Controls.PresentationSource")}.Test({Esc(of.Name!)}{(isInput ? $" as global::{src.Namespace("Visual")}" : "")}, {(isPoint ? $"{Esc(place.Name!)}, null" : $"default, {Esc(place.Name!)}")}, {(isAll ? "false" : "true")}, {(filter is null ? "null" : Esc(filter.Name!))}, {counts})";
        bool isResult = item.Name == "GeometryHitTestResult", isVisual = item.FullName == src.Namespace("Visual");
        return $"{{ {refused}return {found}{(isAll ? isResult ? "" : $".ConvertAll(static hit => {(isVisual ? "" : $"({FormatType(item)})")}hit.VisualHit)" : $" is [var hit, ..] ? hit{(isResult ? "" : isVisual ? ".VisualHit" : $".VisualHit as {FormatType(item)}")} : null")}; }}";
    }

    /// <summary>What is asked of FerroUI for a class of `listed`: its function, and what the first argument of that says from 1 on, a static property of
    /// the class, `new` for its constructor without parameters and `given` for the one with all of them.</summary>
    private (string Function, string[] Asked)? Listed(Type owner)
        => _table.Listed.TryGetValue(owner.FullName ?? "", out var said) && said.Split(' ') is [var function, .. var asked] ? (function, asked) : null;

    private string? Asks(Type owner, string what, ParameterInfo[] given)
        => Listed(owner) is { } listed && Array.IndexOf(listed.Asked, what) is >= 0 and var at
            ? $"({Imports}.{listed.Function}<int>({string.Join(", ", given.Select(static p => $"(int){Esc(p.Name!)}").Prepend($"{at + 1}").Concat(Enumerable.Repeat("0", 3 - given.Length)))}))" : null;

    /// <summary>The call a constructor of a class of `listed` begins with.</summary>
    private string? Listed(Type owner, ConstructorInfo c)
        => Asks(owner, c.GetParameters().Length == 0 ? "new" : "given", c.GetParameters()) is { } numbers ? $" : this{numbers} {{ }}" : null;

    /// <summary>What a class of `listed` is made of: the numbers of FerroUI in the order of its fields, one for a value of an enumeration, and for a list
    /// how many it has and the two of each.</summary>
    private void EmitListed(StringBuilder sb, Type owner, string indent)
    {
        if (Listed(owner) is null) return;
        var set = Binder!.FieldsOf(owner).Select(field => owner.GetProperties(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly).FirstOrDefault(p => AbiModel.Snake(p.Name) == field)
            ?? throw new InvalidOperationException($"{owner.FullName} has no property for {field}")).Select(p =>
        {
            if (p.PropertyType.IsEnum) return (Read: $"{Esc(p.Name)} = ({FormatType(p.PropertyType)})numbers[at++];", Write: $"numbers.Add((int){Esc(p.Name)});");
            var item = p.PropertyType.GenericTypeArguments[0];
            var made = item.GetConstructors().First(static c => c.GetParameters().Length == 2 && c.GetParameters().All(static p => p.ParameterType.IsEnum)).GetParameters();
            var parts = made.Select(part => item.GetProperties().Single(one => one.PropertyType == part.ParameterType).Name);
            return (Read: $"{Esc(p.Name)} = new(numbers[at]); for (int left = numbers[at++]; left > 0; left--) {Esc(p.Name)}.Add(new(({FormatType(made[0].ParameterType)})numbers[at++], ({FormatType(made[1].ParameterType)})numbers[at++]));",
                Write: $"numbers.Add({Esc(p.Name)}.Count); foreach (var one in {Esc(p.Name)}) {{ {string.Join(" ", parts.Select(static part => $"numbers.Add((int)one.{Esc(part)});"))} }}");
        }).ToArray();
        sb.AppendLine($"{indent}/// <summary>What FerroUI says, as `{Listed(owner)!.Value.Function}` gives it.</summary>");
        sb.AppendLine($"{indent}internal {Esc(StripArity(owner.Name))}(global::System.ReadOnlySpan<int> numbers)").AppendLine($"{indent}{{").AppendLine($"{indent}    int at = 0;");
        foreach (var one in set) sb.AppendLine($"{indent}    {one.Read}");
        sb.AppendLine($"{indent}}}");
        sb.AppendLine($"{indent}/// <summary>The same numbers of what it has now, which an application can change.</summary>");
        sb.AppendLine($"{indent}internal int[] Numbers").AppendLine($"{indent}{{").AppendLine($"{indent}    get").AppendLine($"{indent}    {{").AppendLine($"{indent}        var numbers = new global::System.Collections.Generic.List<int>();");
        foreach (var one in set) sb.AppendLine($"{indent}        {one.Write}");
        sb.AppendLine($"{indent}        return numbers.ToArray();").AppendLine($"{indent}    }}").AppendLine($"{indent}}}");
    }

    /// <summary>A parameter that is a set of flags of which a property holds a part: every member of the property is one of the parameter with the same value.</summary>
    private string? PartOf(PropertyInfo property, ParameterInfo parameter)
    {
        var (part, all) = (property.PropertyType, parameter.ParameterType);
        if (!part.IsEnum || !all.IsEnum || part == all || !HasAttr(part, "System.FlagsAttribute") || !HasAttr(all, "System.FlagsAttribute") || !property.Name.EndsWith(parameter.Name!, StringComparison.OrdinalIgnoreCase)) return null;
        long bits = 0;
        foreach (var member in part.GetFields(BindingFlags.Public | BindingFlags.Static))
        {
            var value = Convert.ToInt64(member.GetRawConstantValue());
            if (all.GetField(member.Name)?.GetRawConstantValue() is not { } same || Convert.ToInt64(same) != value) return null;
            bits |= value;
        }
        return $"({FormatType(part)})((int){Esc(parameter.Name!)} & {bits})";
    }

    /// <summary>What a class gives the constructor above it for a parameter none of its own has the name of: the only one that fits and whose name ends as
    /// that of the parameter (`gestureType` for `type`), or what `above` says.</summary>
    private string? Above(ConstructorInfo c, ParameterInfo asked)
    {
        if (c.GetParameters().Where(p => asked.ParameterType.IsAssignableFrom(p.ParameterType)).ToArray() is [var only] && only.Name!.EndsWith(asked.Name!, StringComparison.OrdinalIgnoreCase)) return Esc(only.Name!);
        var said = _table.Above.GetValueOrDefault(c.DeclaringType!.FullName!) is { } all ? System.Text.RegularExpressions.Regex.Split(all, @" (?=\w+=)").Select(static one => one.Split('=', 2)).FirstOrDefault(one => one[0] == asked.Name) : null;
        return said is null ? null : asked.ParameterType.IsEnum ? $"{FormatType(asked.ParameterType)}.{said[1]}" : said[1];
    }

    /// <summary>What a constructor does before all else for parameters it takes no null for (`refused`).</summary>
    private string Refused(Type owner, ConstructorInfo c)
        => !_table.Refused.Contains($"{owner.FullName}.{Signature(c)}") ? "" : string.Concat(c.GetParameters().Where(static p => !p.ParameterType.IsValueType).Select(static p => $" global::System.ArgumentNullException.ThrowIfNull({Esc(p.Name!)});"));
}
