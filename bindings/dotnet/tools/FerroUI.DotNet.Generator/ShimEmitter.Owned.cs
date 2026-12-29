using System;
using System.Linq;
using System.Reflection;
using System.Text;

namespace FerroUI.DotNet.Generator;

/// <summary>The small structs that walk through a list by its count and its indexer.</summary>
internal sealed partial class ShimEmitter
{
    /// <summary>Whether a type is another one, or a generic one of its own parameters.</summary>
    private static bool IsItself(System.Type owner, System.Type t)
        => t == owner || owner.IsGenericTypeDefinition && t.IsGenericType && t.GetGenericTypeDefinition() == owner && t.GetGenericArguments().SequenceEqual(owner.GetGenericArguments());

    /// <summary>The property a method that takes an object apart gives: that of the name, or the only one of the type.</summary>
    private static string? PartOf(System.Type owner, ParameterInfo part)
    {
        if (!part.IsOut) return null;
        var fitting = owner.GetProperties(BindingFlags.Public | BindingFlags.Instance).Where(p => p.GetIndexParameters().Length == 0 && p.PropertyType == part.ParameterType.GetElementType()).ToArray();
        return (fitting.FirstOrDefault(p => p.Name.Equals(part.Name, System.StringComparison.OrdinalIgnoreCase)) ?? (fitting.Length == 1 ? fitting[0] : null))?.Name;
    }

    /// <summary>The list a struct for any list of that kind goes through: it is made from the list alone.</summary>
    private static System.Type? Walked(System.Type t)
        => t is { IsNested: false, IsValueType: true, IsEnum: false } && t.GetInterfaces().Any(static i => i.Name == "IEnumerator`1") && t.GetConstructors() is [var made] && made.GetParameters() is [{ ParameterType: { Name: "IReadOnlyList`1" or "IList`1" } list }] ? list : null;

    /// <summary>Whether a struct inside a type is the enumerator of it: made from it, with the item it is at.</summary>
    private bool IsWalker(System.Type t)
        => Walked(t) != null || t is { IsNested: true, IsValueType: true, IsEnum: false, DeclaringType: { } list } && IsBound(list) && t.GetProperty("Current") != null && t.GetMethod("MoveNext", []) != null
            && t.GetConstructors().Any(c => c.GetParameters() is [var of] && of.ParameterType == list) && list.GetProperty("Count") != null && list.GetProperties().Any(static p => p.GetIndexParameters().Length == 1);

    private bool EmitWalker(StringBuilder sb, System.Type t, string indent)
    {
        if (IsReader(t)) return EmitReader(sb, t, indent);
        if (!IsWalker(t)) return false;
        var (name, list, item) = (Esc(StripArity(t.Name)), FormatType(Walked(t) ?? t.DeclaringType!), FormatType(t.GetProperty("Current")!.PropertyType));
        bool isAny = Walked(t) != null;
        sb.AppendLine($"{indent}{GetTypeVisibility(t)} partial struct {name}{(isAny ? $"{FormatGenericParamList(t.GetGenericArguments(), allowVariance: false).Params} : global::System.Collections.Generic.IEnumerator<{item}>" : "")}");
        sb.AppendLine($"{indent}{{");
        sb.AppendLine($"{indent}    private readonly {list} _list; private readonly int _count; private int _at;");
        sb.AppendLine($"{indent}    public {name}({list} {Esc(t.GetConstructors()[0].GetParameters()[0].Name!)}) {{ _list = {Esc(t.GetConstructors()[0].GetParameters()[0].Name!)}; _count = _list.Count; _at = -1; }}");
        sb.AppendLine($"{indent}    public {item} Current => _list[_at];");
        sb.AppendLine($"{indent}    public bool MoveNext() => ++_at < _count;");
        if (isAny)
        {
            sb.AppendLine($"{indent}    public void Reset() => _at = -1;");
            sb.AppendLine($"{indent}    public void Dispose() {{ }}");
            sb.AppendLine($"{indent}    object global::System.Collections.IEnumerator.Current => Current;");
        }
        sb.AppendLine($"{indent}}}");
        EmittedMembers += 3;
        return true;
    }

    /// <summary>Whether a struct goes once through values that a method gives, and nobody else can make one.</summary>
    private static bool IsReader(System.Type t)
        => t.IsValueType && HasAttr(t, "System.Runtime.CompilerServices.IsByRefLikeAttribute") && t.GetConstructors().Length == 0 && t.GetProperty("Current")?.PropertyType is { IsValueType: true, IsByRef: false } && t.GetMethod("MoveNext", []) != null
            && t.GetMembers(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly).All(static m => m.Name is "Current" or "get_Current" or "MoveNext");

    /// <summary>Such a struct over the values one call of FerroUI gives.</summary>
    private bool EmitReader(StringBuilder sb, System.Type t, string indent)
    {
        var (name, item) = (Esc(t.Name), FormatType(t.GetProperty("Current")!.PropertyType));
        sb.AppendLine($"{indent}{GetTypeVisibility(t)} ref partial struct {name}");
        sb.AppendLine($"{indent}{{");
        sb.AppendLine($"{indent}    private readonly {item}[] _items; private int _next;");
        sb.AppendLine($"{indent}    internal {name}({item}[] items) => _items = items;");
        sb.AppendLine($"{indent}    public {item} Current => _items[_next - 1];");
        sb.AppendLine($"{indent}    public bool MoveNext() => _next < _items.Length && ++_next > 0;");
        sb.AppendLine($"{indent}}}");
        EmittedMembers += 2;
        return true;
    }

    /// <summary>The method that gives the walker of a list.</summary>
    private string? Walk(System.Type owner, MethodInfo m)
        => m.Name == "GetEnumerator" && m.GetParameters().Length == 0 && (IsWalker(m.ReturnType) && m.ReturnType.DeclaringType == owner
            || m.ReturnType.IsValueType && m.ReturnType.GetConstructors().Any(c => c.GetParameters() is [var of] && of.ParameterType.IsAssignableFrom(owner))) ? "=> new(this);" : null;

    /// <summary>The generic twin of a method that takes a type and gives an object: `Get&lt;T&gt;()` of `Get(Type)`, or `Get&lt;T&gt;(out T)`, which says whether there is one.</summary>
    private static string? OfType(System.Type owner, MethodInfo m)
    {
        if (!m.IsGenericMethod || m.GetGenericArguments() is not [var asked]) return null;
        var given = m.GetParameters();
        bool isExtension = m.IsStatic && HasAttr(m, "System.Runtime.CompilerServices.ExtensionAttribute");
        if (m.IsStatic && !isExtension) return null;
        var (self, on) = isExtension ? (given[0].ParameterType, Esc(given[0].Name!)) : (owner, "this");
        if (isExtension) given = given[1..];
        var room = given is [.., { IsOut: true } last] && last.ParameterType.GetElementType() == asked && m.ReturnType.FullName == "System.Boolean" ? last : null;
        if (room == null && m.ReturnType != asked) return null;
        if (room != null) given = given[..^1];
        if (!self.GetMethods().Any(o => o.Name == m.Name && !o.IsGenericMethod && o.ReturnType.FullName == "System.Object" && o.GetParameters() is [{ ParameterType.FullName: "System.Type" }, .. var rest]
            && rest.Select(static p => p.ParameterType).SequenceEqual(given.Select(static p => p.ParameterType)))) return null;
        var call = $"({asked.Name}){on}.{Esc(m.Name)}({string.Join(", ", given.Select(static p => Esc(p.Name!)).Prepend($"typeof({asked.Name})"))})";
        return room == null ? $"=> {call};" : $"=> ({Esc(room.Name!)} = {call}) != null;";
    }

    /// <summary>What compares a struct that is nothing but its public fields. Those of a union that lie over each other are compared once.</summary>
    private string? FieldComparison(System.Type owner, MethodInfo m)
    {
        if (!owner.IsValueType || m.IsStatic) return null;
        const BindingFlags Instance = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance;
        var fields = owner.GetFields(Instance);
        if (fields.Length == 0 || !fields.All(static f => f.IsPublic)) return null;
        if (owner.IsExplicitLayout) fields = fields.DistinctBy(static f => f.GetCustomAttributesData().FirstOrDefault(static a => a.AttributeType.Name == "FieldOffsetAttribute")?.ConstructorArguments[0].Value).ToArray();
        var ps = m.GetParameters();
        if (IsEqualsOf(owner, m)) return $"=> {string.Join(" && ", fields.Select(f => $"{Esc(f.Name)}.Equals({Esc(ps[0].Name!)}.{Esc(f.Name)})"))};";
        if (m.Name == "Equals" && ps is [{ ParameterType.FullName: "System.Object" }]) return $"=> {Esc(ps[0].Name!)} is {FormatType(owner)} known && Equals(known);";
        return m.Name == "GetHashCode" && ps.Length == 0 && fields.Length <= 8 ? $"=> global::System.HashCode.Combine({string.Join(", ", fields.Select(f => Esc(f.Name)))});" : null;
    }

    /// <summary>A converter from the text of markup: it has the name of the type whose `Parse` reads the text.</summary>
    private string? TextConverter(System.Type owner, MethodInfo m)
    {
        if (!DerivesFrom(owner, "System.ComponentModel.TypeConverter") || !owner.Name.EndsWith("Converter", System.StringComparison.Ordinal)) return null;
        var name = owner.Name[..^"Converter".Length];
        if (name.EndsWith("Type", System.StringComparison.Ordinal)) name = name[..^"Type".Length];
        var made = _table.Converters.GetValueOrDefault(owner.FullName!) is { } other ? owner.Assembly.GetType(other) ?? _plain.Find(owner, _profile.SourceAssembly("Base"), other) : owner.Assembly.GetTypes().Where(t => t.Name == name && t.IsPublic).OrderByDescending(t => t.Namespace == owner.Namespace).FirstOrDefault();
        var parse = made?.GetMethods(BindingFlags.Public | BindingFlags.Static).Where(static p => p.Name == "Parse" && p.GetParameters() is [{ ParameterType.FullName: "System.String" }, ..]).OrderBy(static p => p.GetParameters().Length)
            .FirstOrDefault(static p => p.GetParameters().Skip(1).All(static a => a.ParameterType.FullName is "System.Globalization.CultureInfo" or "System.IFormatProvider"));
        var ps = m.GetParameters();
        if (parse == null) return made is { IsEnum: false } ? NamedValues(made, m) : null;
        if (m.Name == "CanConvertFrom") return $"=> {Esc(ps[^1].Name!)} == typeof(string);";
        if (m.Name != "ConvertFrom") return null;
        var culture = string.Concat(parse.GetParameters().Skip(1).Select(static _ => ", global::System.Globalization.CultureInfo.InvariantCulture"));
        return $"=> {Esc(ps[^1].Name!)} is string text ? {FormatType(made!)}.Parse(text{culture}) : null;";
    }

    /// <summary>A converter of a type whose texts are the names of the values it has itself.</summary>
    private string? NamedValues(System.Type made, MethodInfo m)
    {
        var values = made.GetProperties(BindingFlags.Public | BindingFlags.Static | BindingFlags.DeclaredOnly).Where(p => p.PropertyType == made && p.GetSetMethod() == null).Select(static p => p.Name).ToArray();
        if (values.Length == 0 || m.Name is not ("CanConvertFrom" or "ConvertFrom")) return null;
        var given = Esc(m.GetParameters()[^1].Name!);
        return m.Name == "CanConvertFrom" ? $"=> {given} == typeof(string);"
            : $"=> {given} switch {{ {string.Join(", ", values.Select(v => $"\"{v}\" => {FormatType(made)}.{Esc(v)}"))}, _ => throw new global::System.NotSupportedException($\"'{{{given}}}' is no {made.Name}: {string.Join(", ", values)}\") }};";
    }

    /// <summary>Whether a class is nothing but its identity, as the names of the properties of automation are.</summary>
    private static bool IsToken(System.Type t)
        => t is { IsClass: true, IsSealed: true, IsAbstract: false, IsGenericType: false } && t.BaseType?.FullName == "System.Object" && t.GetConstructors().Length == 0
            && t.GetMembers(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly).All(static m => m.MemberType == MemberTypes.Constructor);

    /// <summary>The operators of a type that has an order.</summary>
    private string? Order(System.Type owner, MethodInfo m)
        => m.Name is "op_LessThan" or "op_GreaterThan" or "op_LessThanOrEqual" or "op_GreaterThanOrEqual" && m.GetParameters() is [var a, var b] && a.ParameterType == owner && b.ParameterType == owner
            && owner.GetMethods().Any(o => o.Name == "CompareTo" && o.GetParameters() is [var other] && other.ParameterType == owner)
            ? IsBound(owner) && Binder!.IsNumber(owner) && Binder.Fields(owner).First().Name is { } number ? $"=> {Esc(a.Name!)}.{number} {Operators[m.Name]} {Esc(b.Name!)}.{number};" : $"=> {Esc(a.Name!)}.CompareTo({Esc(b.Name!)}) {Operators[m.Name]} 0;" : null;

    /// <summary>The fields of a class whose members give FerroUI what the objects in them say (<c>fed</c>).</summary>
    private FieldInfo[] FedFields(Type t)
        => _table.Fed.Keys.Any(key => key.StartsWith(t.FullName + ".", StringComparison.Ordinal)) ? t.GetFields(BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly) : [];

    /// <summary>The constructor of such a class keeps what it is given.</summary>
    private string? Feeding(Type owner, ConstructorInfo c)
        => FedFields(owner).Select(field => (field.Name, Given: c.GetParameters().FirstOrDefault(p => p.ParameterType == field.FieldType))).Where(static pair => pair.Given is not null).ToArray() is { Length: > 0 } kept
            ? $"{{ {string.Join(" ", kept.Select(static pair => $"{pair.Name} = {Esc(pair.Given!.Name!)};"))} }}" : null;
}
