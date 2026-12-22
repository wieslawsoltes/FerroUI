using System;
using System.Reflection;

namespace FerroUI.Avalonia.Generator;

/// <summary>Properties of which FerroUI has the value in the object itself (<c>placed</c> of <c>bind.json</c>), or above it in one of its trees (<c>trees</c>).</summary>
internal sealed partial class ShimEmitter
{
    /// <summary>How such a property is read, and set where it can be. A direct one is written with its accessors for FerroUI (<see cref="ElementBinder"/>), unless it is one of a tree: what
    /// happens in those is told by itself.</summary>
    private (string Read, string? Write)? Placed(Type owner, PropertyInfo p, string type, bool isSet)
    {
        if (_table.Trees.GetValueOrDefault($"{owner.FullName}.{p.Name}") is { } above)
        {
            // It may be a property of that: `Calendar.BlackoutDates`.
            var (place, part) = above.Split('.') is [var first, var second] ? (first, second) : (above, null);
            string found = $"Above(global::FerroUI.Avalonia.Interop.FerroTree.{place})", of = type.TrimEnd('?'), tree = $"{{ PutBelow(global::FerroUI.Avalonia.Interop.FerroTree.{place}, value); }}";
            if (part != null) return ($"({found} as {FormatType(owner.Assembly.GetType($"{owner.Namespace}.{place}", throwOnError: true)!)})?.{part}", null);
            // A tree says of what type those above are.
            return (place == p.Name ? $"global::System.Runtime.CompilerServices.Unsafe.As<{of}>({found})" : $"{found} as {of}", tree);
        }
        if (Binder is not { } binder || owner.GetField(p.Name + "Property", BindingFlags.Public | BindingFlags.Static) != null || binder.InPlace(owner, p) is not { } read) return null;
        return isSet ? binder.Setter(owner, p) is { } write ? (read, write) : null : (read, null);
    }
}
