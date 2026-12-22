using System;
using System.Linq;
using System.Reflection;

namespace FerroUI.Avalonia.Generator;

/// <summary>Types that are all shape: what .NET asks of them says what their members do.</summary>
internal sealed partial class ShimEmitter
{
    /// <summary>What a list that nobody changes by its interfaces of .NET answers there (`unchanging` of the table, with the words of its error): from its own indexer, its count and
    /// its enumerator.</summary>
    private string? Unchanging(Type owner, MethodInfo asked)
    {
        if (asked.DeclaringType!.Namespace != "System.Collections" || !_table.Unchanging.TryGetValue(owner.FullName ?? "", out var words)) return null;
        return asked.Name switch
        {
            "get_IsFixedSize" or "get_IsSynchronized" => "=> false;",
            "get_IsReadOnly" => "=> true;",
            "get_SyncRoot" => "=> this;",
            "get_Item" => "=> this[index];",
            "Contains" => "=> ((global::System.Collections.IList)this).IndexOf(value) >= 0;",
            "IndexOf" => "{ int place = 0; foreach (var one in this) { if (Equals(one, value)) return place; place++; } return -1; }",
            "CopyTo" => "{ foreach (var one in this) array.SetValue(one, index++); }",
            "set_Item" or "Add" or "Clear" or "Insert" or "Remove" or "RemoveAt" => $"=> throw new global::System.NotSupportedException(\"{words}\");",
            _ => null,
        };
    }

    /// <summary>The record that has a value for each property of an interface, for those the runtime makes of a block of FerroUI (`valued` of the table), in the order the
    /// interface has them.</summary>
    private string? Valued(Type t) => _table.Valued.TryGetValue(t.FullName ?? "", out var name)
        ? $"internal sealed record {name}({string.Join(", ", t.GetProperties().Select(p => $"{TypeOf(p)} {Esc(p.Name)}"))}) : {FormatType(t)};" : null;

    /// <summary>The two members a scope calls of its owner (`scopes` of the table): one when it is made, and the other when it ends, which it does once.</summary>
    private (string Begins, string Ends)? Scope(Type t) => _table.Scopes.TryGetValue(t.FullName ?? "", out var calls) && calls.Split(' ') is [var begins, var ends] ? (begins, ends) : null;

    private string? Scope(Type t, ConstructorInfo c, string visibility)
        => Scope(t) is { } calls && c.GetParameters() is [var owner] ? $"private {FormatType(owner.ParameterType)}? _of; {visibility} {Esc(StripArity(t.Name))}({FormatParameters([owner])}) => (_of = {Esc(owner.Name!)}).{calls.Begins}();" : null;

    private string? Scope(Type t, MethodInfo m) => m.Name == "Dispose" && Scope(t) is { } calls ? $"{{ _of?.{calls.Ends}(); _of = null; }}" : null;
}
