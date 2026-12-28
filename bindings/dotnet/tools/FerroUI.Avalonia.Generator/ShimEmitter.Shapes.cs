using System;
using System.Linq;
using System.Reflection;

namespace FerroUI.Avalonia.Generator;

/// <summary>Types that are all shape: what .NET asks of them says what their members do.</summary>
internal sealed partial class ShimEmitter
{
    private string? Shape(Type owner, MethodInfo asked) => Unchanging(owner, asked) ?? Binder?.Keyed(owner, asked);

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

    /// <summary>Whether a value is one that <c>await</c> asks: the object that has the awaiter, or the awaiter, each made with who goes on, the task before that, and how.</summary>
    private static bool IsAwaited(Type t)
        => t.IsValueType && t.GetConstructors(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance) is [var made] && made.GetParameters() is [_, { ParameterType.Namespace: "System.Threading.Tasks" }, _]
            && t.GetMethods().Any(static m => m.Name is "GetAwaiter" or "OnCompleted");

    /// <summary>The lists a constructor is given for properties that only have them: each goes by its type and its name but for the last word, as <c>deselectedIndices</c> for
    /// <c>DeselectedIndexes</c>.</summary>
    private static (PropertyInfo Property, ParameterInfo Given)[]? Lists(Type t, ConstructorInfo c)
    {
        static string First(string name) => name[..Math.Max(0, name.AsSpan().LastIndexOfAnyInRange('A', 'Z'))];
        var own = t.GetProperties(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly);
        var lists = c.GetParameters().Select(p => (Property: (p.IsOptional && IsRow(p.ParameterType)
            && own.Where(o => o.SetMethod is null && o.PropertyType == p.ParameterType && string.Equals(First(o.Name), First(p.Name!), StringComparison.OrdinalIgnoreCase)).ToArray() is [var one] ? one : null)!, Given: p)).ToArray();
        return lists.Length > 1 && Array.TrueForAll(lists, static one => one.Property != null) ? lists : null;
    }

    /// <summary>What the constructor of such a type does, and the fields it has for that.</summary>
    private string? Shaped(Type t, ConstructorInfo c)
    {
        var ps = c.GetParameters();
        if (Scope(t) is { } calls && ps is [var owner]) return $"=> (_of = {Esc(owner.Name!)}).{calls.Begins}(); private {FormatType(owner.ParameterType)}? _of;";
        if (IsAwaited(t)) return $"=> ({string.Join(", ", ps.Select(static p => "_" + p.Name))}) = ({string.Join(", ", ps.Select(static p => Esc(p.Name!)))});{string.Concat(ps.Select(p => $" private readonly {TypeOf(p)} _{p.Name};"))}";
        if (IsState(t) && ps is [var pushing] && pushing.ParameterType == t.DeclaringType) return $": this({Esc(pushing.Name!)}, {Esc(pushing.Name!)}._level{(Ends(t.DeclaringType).Length > 0 ? ", 0" : "")}) {{ }}";
        // One that is not there is empty.
        return Lists(t, c) is { } lists ? $"{{ {string.Concat(lists.Select(static one => $"{Esc(one.Property.Name)} = {Esc(one.Given.Name!)} ?? []; "))}}}" : null;
    }

    private string? Shaped(Type t, MethodInfo m)
    {
        if (Scope(t) is { } calls && m.Name == "Dispose") return $"{{ _of?.{calls.Ends}(); _of = null; }}";
        // A list of the type of an application as one of objects: itself where it is one, else the same copy each time.
        if (m.Name.StartsWith("GetUntyped", StringComparison.Ordinal) && IsRow(m.ReturnType) && t.GetProperty(m.Name["GetUntyped".Length..], BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly) is { } typed)
            return $"=> _untyped{typed.Name} ??= {Esc(typed.Name)} as {TypeOf(m.ReturnParameter)} ?? [.. {Esc(typed.Name)}]; private {TypeOf(m.ReturnParameter)}? _untyped{typed.Name};";
        if (!IsAwaited(t) || t.GetConstructors(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance)[0].GetParameters().Select(static p => "_" + p.Name).ToArray() is not [var by, var task, var how]) return null;
        return m.Name switch
        {
            "GetAwaiter" => $"=> new({by}, {task}, {how});",
            "OnCompleted" when m.GetParameters() is [var rest] => $"{{ if ({task} is {{ IsCompleted: false }}) {{ var (by, how) = ({by}, {how}); {task}.ConfigureAwait(false).GetAwaiter().OnCompleted(() => by.Post({Esc(rest.Name!)}, how)); }} else {by}.Post({Esc(rest.Name!)}, {how}); }}",
            "GetResult" => $"{{ {task}?.GetAwaiter().GetResult(); }}",
            _ => null,
        };
    }
}
