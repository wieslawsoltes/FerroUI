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
        // How far it is up to another element, and where two meet, FerroUI says by their addresses.
        string Steps(string below, string above) => $"global::FerroUI.Avalonia.Interop.FerroImports.TreeDistance((void*){below}.NativeAddress, {above}, {(tree == "Visual" ? "true" : "false")})";
        if (said == "IsAncestorOf" && rest is [var target])
            return $"=> {Esc(target.Name!)} is global::Avalonia.AvaloniaObject __below && {from} is global::Avalonia.AvaloniaObject __above ? {Steps("__below", "(void*)__above.NativeAddress")} > 0 : "
                + (tree == "Visual" ? "false;" : $"{Esc(target.Name!)} != null && global::System.Linq.Enumerable.Contains(global::Avalonia.AvaloniaObject.Walk({Esc(target.Name!)}, {Through("Ancestors")}, false), {from});");
        if (said == "CalculateDistanceFromRoot") return $"{{ global::System.ArgumentNullException.ThrowIfNull({from}); return {Steps(from, "null")}; }}";
        if (said == "CalculateDistanceFromAncestor" && rest is [var top])
            return $"{{ global::System.ArgumentNullException.ThrowIfNull({from}); return {Esc(top.Name!)} is null ? -1 : {Steps(from, $"(void*){Esc(top.Name!)}.NativeAddress")}; }}";
        if (said == "FindCommonAncestor" && rest is [var second])
            return $"=> {from} is null || {Esc(second.Name!)} is null ? null : ({FormatType(m.ReturnType)}?)global::Avalonia.AvaloniaObject.At((nint)global::FerroUI.Avalonia.Interop.FerroImports.TreeCommon((void*){from}.NativeAddress, (void*){Esc(second.Name!)}.NativeAddress));";
        if (said == "GetParent") return $"=> {from}.{tree}Parent{(m.IsGenericMethod ? $" as {FormatType(m.ReturnType)}" : "")};";
        return said == "GetSiblings" ? $"=> {from}.{tree}Parent?.{tree}Children ?? global::System.Linq.Enumerable.Empty<{FormatType(first.ParameterType)}>();" : null;
    }
}
