using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;

namespace FerroUI.Avalonia.Generator;

/// <summary>Classes whose objects are what their constructors were given until something needs the object of FerroUI (<c>described</c>): one that is drawn, changed or asked
/// for more. One that is only measured has no handle, so nothing of it is left to release.</summary>
internal sealed partial class AbiBinder
{
    /// <summary>Whether the objects of a class begin as a description.</summary>
    public bool IsDescribed(Type owner) => IsOwned(owner) && table.Described.Keys.Any(key => key.StartsWith(owner.FullName + ".", StringComparison.Ordinal));

    /// <summary>What the constructors of such a class are given, once each, and whether all of them are.</summary>
    private static (ParameterInfo Is, bool IsInAll)[] Description(Type owner)
    {
        var all = owner.GetConstructors().Select(static c => c.GetParameters()).ToArray();
        return [.. all.SelectMany(static ps => ps).DistinctBy(static p => p.Name).Select(p => (p, all.All(ps => ps.Any(o => o.Name == p.Name))))];
    }

    /// <summary>The members of such a class beside those of its properties: what it is described with, and what makes the object of that.</summary>
    private IEnumerable<string> DescribedMembers(Type owner)
    {
        foreach (var (p, _) in Description(owner)) yield return $"private readonly {format(p.ParameterType)}{(p.ParameterType.IsValueType ? "" : "?")} _{p.Name};";
        // The constructor that was called is the one that has all its values.
        var makes = owner.GetConstructors().Select(c =>
        {
            var own = c.GetParameters().Where(p => Description(owner).Any(one => one.Is.Name == p.Name && !one.IsInAll)).Select(static p => $"_{p.Name} != null").ToArray();
            return (If: own.Length > 0 ? $"if ({string.Join(" && ", own)}) " : "", Make: $"Make({string.Join(", ", c.GetParameters().Select(static p => $"_{p.Name}{(p.ParameterType.IsValueType ? "" : "!")}"))});");
        }).OrderByDescending(static one => one.If.Length > 0);
        yield return $"private global::FerroUI.Avalonia.Interop.FerroOwned Made() {{ {string.Join(" else ", makes.Select(static one => one.If + one.Make))} return _ferro!; }}";
    }

    /// <summary>The constructor of such a class. A list the object gives back is the one it was given, as in the official packages; any other is read here.</summary>
    public string Describe(Type owner, ConstructorInfo c)
        => $"{{ {string.Join(" ", c.GetParameters().Select(p => $"_{p.Name} = {(p.ParameterType.IsValueType ? Escape(p.Name!) : ListOf(p.ParameterType) == null || owner.GetProperties().Any(o => IsOf(o, p)) ? $"FerroBound.NotNull({Escape(p.Name!)})" : $"FerroBound.Items({Escape(p.Name!)}).ToArray()")};"))} }}";

    private static bool IsOf(PropertyInfo property, ParameterInfo p) => string.Equals(property.Name, p.Name, StringComparison.OrdinalIgnoreCase);

    /// <summary>What a getter of such a class says before there is an object: the value it was given, or what the table has for it, which is an expression or the function
    /// that takes the description. What that gives stays with the description.</summary>
    private List<string> SaidByDescription(Type owner, PropertyInfo p, ref string read)
    {
        List<string> members = [];
        string before = "";
        // What nobody can change is that of the object too.
        if (Description(owner).FirstOrDefault(one => IsOf(p, one.Is)).Is is { } given) before = $"if ({(p.SetMethod == null ? "" : "_ferro is null && ")}_{given.Name} is {{ }} given) return given; ";
        if (table.Described.TryGetValue($"{owner.FullName}.{p.Name}", out var says))
        {
            if (says.StartsWith("=> ", StringComparison.Ordinal)) before += $"if (_ferro is null) return {says["=> ".Length..]}; ";
            else
            {
                var takes = model.Members[FormOf(owner).Type!.Path].FirstOrDefault(i => i.Name == says && i.Receiver == null)?.Parameters ?? throw new InvalidDataException($"bind.json: {owner.FullName} has no function {says}.");
                var values = takes.Select(taken => Description(owner).First(one => string.Equals(one.Is.Name, taken.Name.Replace("_", "", StringComparison.Ordinal), StringComparison.OrdinalIgnoreCase)))
                    .Select(static one => ($"_{one.Is.Name}{(one.IsInAll ? one.Is.ParameterType.IsValueType ? "" : "!" : " ?? []")}", Passed(one.Is), false)).ToArray();
                var asks = Bind(owner, [says], true, values, p.PropertyType, []) ?? throw new InvalidDataException($"bind.json: {owner.FullName}.{says}: {Why}");
                members = [$"private {format(p.PropertyType)}? _{AbiModel.Snake(p.Name)};", $"private {format(p.PropertyType)} Described{p.Name}() {asks}"];
                before += $"if (_ferro is null) return _{AbiModel.Snake(p.Name)} ??= Described{p.Name}(); ";
            }
        }
        if (before.Length > 0) read = $"{{ {before}{read["{ ".Length..]}";
        return members;
    }
}
