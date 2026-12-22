using System;
using System.Linq;
using System.Reflection;

namespace FerroUI.Avalonia.Generator;

/// <summary>The members that go through a tree, whose elements and order FerroUI has.</summary>
internal sealed partial class ShimEmitter
{
    /// <summary>The body of a method that lists or finds what is above or below an element, by its name: <c>GetSelfAndVisualDescendants</c>,
    /// <c>FindLogicalAncestorOfType</c>. The table says which tree the methods of a class go through.</summary>
    private string? Way(Type owner, MethodInfo m)
    {
        if (!_table.Walks.TryGetValue(owner.FullName ?? "", out var tree) || !m.IsStatic || m.GetParameters() is not [{ } first, .. var rest]) return null;
        var from = Esc(first.Name!);
        var said = m.Name.Replace(tree, "", StringComparison.Ordinal);
        string Through(string ends) => $"global::FerroUI.Avalonia.Interop.FerroWalk.{tree}{ends}";
        if (said is "GetAncestors" or "GetDescendants" or "GetSelfAndAncestors" or "GetSelfAndDescendants")
            return $"=> global::Avalonia.AvaloniaObject.Walk({from} ?? throw new global::System.ArgumentNullException(nameof({from})), {Through(said.EndsWith("Ancestors", StringComparison.Ordinal) ? "Ancestors" : "Descendants")}, {(said.StartsWith("GetSelf", StringComparison.Ordinal) ? "true" : "false")});";
        if (said is "FindAncestorOfType" or "FindDescendantOfType")
            return $"=> global::Avalonia.AvaloniaObject.Find<{FormatType(m.ReturnType)}>({from}, {Through(said == "FindAncestorOfType" ? "Ancestors" : "Descendants")}, {string.Join(", ", rest.Select(static p => Esc(p.Name!)))});";
        if (said == "IsAncestorOf" && rest is [var target] && Binder?.Extension(m) is null)
            return $"=> {Esc(target.Name!)} != null && global::System.Linq.Enumerable.Contains(global::Avalonia.AvaloniaObject.Walk({Esc(target.Name!)}, {Through("Ancestors")}, false), {from});";
        if (said == "GetParent") return $"=> {from}.{tree}Parent{(m.IsGenericMethod ? $" as {FormatType(m.ReturnType)}" : "")};";
        return said == "GetSiblings" ? $"=> {from}.{tree}Parent?.{tree}Children ?? global::System.Linq.Enumerable.Empty<{FormatType(first.ParameterType)}>();" : null;
    }
}
