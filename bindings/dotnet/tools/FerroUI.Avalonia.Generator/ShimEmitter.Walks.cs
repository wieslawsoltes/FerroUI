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
        string isVisual = tree == "Visual" ? "true" : "false";
        if (said is "GetDescendants" or "GetSelfAndDescendants")
            return $"=> global::Avalonia.AvaloniaObject.Down({from} ?? throw new global::System.ArgumentNullException(nameof({from})), {isVisual}, {(said == "GetSelfAndDescendants" ? "true" : "false")});";
        if (said == "FindDescendantOfType")
            return $"=> global::Avalonia.AvaloniaObject.Find<{FormatType(m.ReturnType)}>({from}, {isVisual}, {string.Join(", ", rest.Select(static p => Esc(p.Name!)))});";
        // A way up is a loop over the parents, as in the original. A parent of the visual tree that is known is one test for each step: the property would be a second one.
        const string Take = "__above = global::System.Runtime.CompilerServices.Unsafe.As<global::Avalonia.Visual>";
        string Up(string first, string does) => tree != "Visual" ? $"for (var __above = {first}; __above != null; __above = __above.{tree}Parent) {does}"
            : $"var __above = {first}; if (__above != null) while (true) {{ {does} if (__above.KnownAbove is {{ }} __known) {Take}(__known); "
            + $"else if (__above.LookAbove(global::FerroUI.Avalonia.Interop.FerroTree.VisualParent) is {{ }} __found) {Take}(__found); else break; }}";
        if (said is "GetAncestors" or "GetSelfAndAncestors")
            return $"{{ global::System.ArgumentNullException.ThrowIfNull({from}); {Up(said == "GetAncestors" ? $"{from}.{tree}Parent" : from, "yield return __above;")} }}";
        if (said == "FindAncestorOfType" && rest is [var self, ..])
            return $"{{ {Up($"{Esc(self.Name!)} ? {from} : {from}?.{tree}Parent", $"if (__above is {FormatType(m.ReturnType)} __one{(rest is [_, var wanted] ? $" && {Esc(wanted.Name!)}?.Invoke(__one) != false" : "")}) return __one;")} return null; }}";
        // How far it is up to another element, and where two meet, is read by their addresses (`ways` in shared.rs).
        const string Ways = "global::FerroUI.Avalonia.Interop.FerroWays";
        string Steps(string below, string above) => $"{Ways}.Distance((byte*){below}.AddressInTree, (byte*){above}.NativeAddress, {isVisual})";
        if (said == "IsAncestorOf" && rest is [var target])
            return $"{{ {Up($"{Esc(target.Name!)}?.{tree}Parent", $"if (__above == {from}) return true;")} return false; }}";
        if (said == "CalculateDistanceFromRoot") return $"{{ global::System.ArgumentNullException.ThrowIfNull({from}); return {Ways}.Depth((byte*){from}.AddressInTree, {isVisual}); }}";
        if (said == "CalculateDistanceFromAncestor" && rest is [var top])
            return $"{{ global::System.ArgumentNullException.ThrowIfNull({from}); return {Esc(top.Name!)} is null ? -1 : {Steps(from, Esc(top.Name!))}; }}";
        if (said == "FindCommonAncestor" && rest is [var second])
            return $"=> {from} is null || {Esc(second.Name!)} is null ? null : global::System.Runtime.CompilerServices.Unsafe.As<{FormatType(m.ReturnType)}>(global::Avalonia.AvaloniaObject.At((nint){Ways}.Common((byte*){from}.AddressInTree, (byte*){Esc(second.Name!)}.NativeAddress)));";
        if (said == "GetParent") return $"=> {from}.{tree}Parent{(m.IsGenericMethod ? $" as {FormatType(m.ReturnType)}" : "")};";
        return said == "GetSiblings" ? $"=> {from}.{tree}Parent?.{tree}Children ?? global::System.Linq.Enumerable.Empty<{FormatType(first.ParameterType)}>();" : null;
    }
}
