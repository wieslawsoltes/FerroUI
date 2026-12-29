using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Text;

namespace FerroUI.DotNet.Generator;

/// <summary>What a static class keeps beside an object of .NET that FerroUI does not know (<c>beside</c>): the <c>Set…</c> and <c>Get…</c> of a name share one table
/// that lets go of the object. A value may be a control or a template of one, which builds it each time somebody asks.</summary>
internal sealed partial class ShimEmitter
{
    private string[] BesideOf(Type t) => _table.Beside.TryGetValue(t.FullName ?? "", out var names) ? names.Split(' ') : [];

    /// <summary>The template a value of the name may be.</summary>
    private static Type? TemplateOf(Type owner, string name)
        => owner.GetMethods(BindingFlags.Public | BindingFlags.Static).Where(m => m.Name == "Set" + name).Select(static m => m.GetParameters()[^1].ParameterType).FirstOrDefault(static t => t.IsConstructedGenericType && t.GetGenericTypeDefinition().FullName == ProjectionProfile.Current.Source.Namespace("Controls.ITemplate`1"));

    private void EmitBeside(StringBuilder sb, Type t, string indent)
    {
        foreach (var name in BesideOf(t)) sb.AppendLine($"{indent}private static readonly global::System.Runtime.CompilerServices.ConditionalWeakTable<object, object> s_{name} = new();");
    }

    /// <summary>What there is beside an object.</summary>
    private string Beside(Type owner, string name, Type type, string target)
        => TemplateOf(owner, name) is { } template ? $"s_{name}.TryGetValue({target}, out var kept{name}) ? kept{name} is {FormatType(template)} made{name} ? made{name}.Build() : ({FormatType(type)})kept{name} : null"
            : $"s_{name}.TryGetValue({target}, out var kept{name}) ? kept{name} : null";

    private string? Beside(Type owner, MethodInfo m)
    {
        if (BesideOf(owner) is not { Length: > 0 } names || !m.IsStatic) return null;
        var ps = m.GetParameters();
        var name = names.FirstOrDefault(n => m.Name == "Set" + n && ps.Length == 2 || m.Name == "Get" + n && ps.Length == 1);
        if (name != null)
        {
            // An element has the value in the property of the name, where that takes all there are.
            var template = TemplateOf(owner, name);
            if (IsBaseObject(ps[0].ParameterType) && template is null && owner.GetField(name + "Property", BindingFlags.Public | BindingFlags.Static) != null) return null;
            string target = Esc(ps[0].Name!);
            if (ps.Length == 1) return $"=> {Beside(owner, name, m.ReturnType, target)};";
            string value = Esc(ps[1].Name!);
            // An element is not shown by another one that is there already: it may be in that itself.
            string isNone = $"{value} is null{(template != null && ps[1].ParameterType != template && IsBaseObject(ps[0].ParameterType) ? $" || {target} is global::{_profile.Source.Namespace("Visual")}" : "")}";
            return $"{{ if ({isNone}) s_{name}.Remove({target}); else s_{name}.AddOrUpdate({target}, {value}); }}";
        }
        // What the class makes of an object with all that is beside it, which FerroUI is given by the names: the object as each of the types that have something.
        if (ps is not [{ ParameterType.FullName: "System.Object" } one]) return null;
        var kinds = owner.GetMethods(BindingFlags.Public | BindingFlags.Static).Where(g => names.Any(n => g.Name == "Get" + n)).Select(static g => g.GetParameters()[0].ParameterType).Distinct().ToArray();
        return Binder?.With(owner, m, asked => names.FirstOrDefault(n => AbiModel.Snake(n) == asked) is { } kept
            ? (Beside(owner, kept, owner.GetMethods().First(g => g.Name == "Get" + kept).ReturnType, Esc(one.Name!)), owner.GetMethods().First(g => g.Name == "Get" + kept).ReturnType)
            : kinds.FirstOrDefault(k => AbiModel.Snake(k.Name) == asked || AbiModel.Snake(k.Name.Replace(_profile.Source.TypePrefix, "Ferro", StringComparison.Ordinal)) == asked) is { } kind ? ($"{Esc(one.Name!)} as {FormatType(kind)}", kind) : null);
    }
}
