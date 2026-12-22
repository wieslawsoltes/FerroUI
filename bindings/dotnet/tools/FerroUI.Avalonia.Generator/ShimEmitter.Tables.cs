using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text;
using System.Text.RegularExpressions;

namespace FerroUI.Avalonia.Generator;

/// <summary>Classes whose state the library of this package has (<c>tables</c> in <c>bind.json</c>): each member is the function of its name in one
/// Rust file. The file <c>managed_registry.rs</c> has <c>ferro_avalonia_registry_*</c>, and <c>registry</c> is the parameter for the number of the
/// object, which <c>_new</c> gives and <c>_free</c> takes back.</summary>
/// <remarks>The names of the parameters say what is passed: <c>type_</c> the address of a type, given or that of an object; <c>name</c>, a text;
/// <c>numbers</c> and <c>capacity</c> the room for a list; any other one the property of that name of what the member is given last. The answer is the
/// number of such an object, 0 for none, where <c>Find</c> gives null and <c>Get</c> throws; <c>i32::MIN</c> asks for the classes of the type; another
/// negative one is a status. A function with <c>owner</c> answers with the object itself where that is the type, which is seen here without a call.</remarks>
internal sealed partial class ShimEmitter
{
    private readonly Dictionary<string, Dictionary<string, (string Name, string Type)[]>> _tables = new(StringComparer.Ordinal);

    /// <summary>The folder of the Rust source of the library.</summary>
    public string Library { get; init; } = "";

    private static string Pascal(string snake) => string.Concat(snake.Split('_', StringSplitOptions.RemoveEmptyEntries).Select(static word => char.ToUpperInvariant(word[0]) + word[1..]));

    /// <summary>The functions of the file of a class by their names, with their parameters.</summary>
    private Dictionary<string, (string Name, string Type)[]>? TableOf(Type t, out string prefix)
    {
        prefix = "";
        if (!_table.Tables.TryGetValue(t.FullName ?? "", out var file)) return null;
        prefix = Path.GetFileNameWithoutExtension(file)["managed_".Length..];
        if (_tables.TryGetValue(file, out var known)) return known;
        known = Regex.Matches(File.ReadAllText(Path.Combine(Library, file)), $@"extern ""C"" fn ferro_avalonia_{prefix}_(\w+)\(([^)]*)\)").ToDictionary(static f => f.Groups[1].Value,
            static f => Regex.Matches(f.Groups[2].Value, @"(\w+): ([^,]+)").Select(static p => (p.Groups[1].Value, p.Groups[2].Value)).ToArray(), StringComparer.Ordinal);
        return _tables[file] = known;
    }

    /// <summary>What an object of such a class has: its number. The classes a type derives from are told once, when they are constructed; one that may
    /// be unloaded stays as long as its address is known.</summary>
    private void EmitTable(StringBuilder sb, Type t, string indent)
    {
        if (TableOf(t, out var prefix) is not { } functions) return;
        sb.AppendLine($"{indent}private readonly int _number = global::FerroUI.Avalonia.Interop.FerroImports.{Pascal(prefix)}New();");
        sb.AppendLine($"{indent}~{Esc(t.Name)}() => global::FerroUI.Avalonia.Interop.FerroImports.{Pascal(prefix)}Free(_number);");
        if (!functions.ContainsKey("type")) return;
        sb.AppendLine($"{indent}[global::System.Diagnostics.CodeAnalysis.UnconditionalSuppressMessage(\"Trimming\", \"IL2059\", Justification = \"What was trimmed has registered nothing.\")]");
        sb.AppendLine($"{indent}private static void Introduce(global::System.Type type)");
        sb.AppendLine($"{indent}{{");
        sb.AppendLine($"{indent}    for (var next = type; next != null; next = next.BaseType)");
        sb.AppendLine($"{indent}    {{");
        sb.AppendLine($"{indent}        global::System.Runtime.CompilerServices.RuntimeHelpers.RunClassConstructor(next.TypeHandle);");
        sb.AppendLine($"{indent}        if (global::FerroUI.Avalonia.Interop.FerroImports.{Pascal(prefix)}Type(next.TypeHandle.Value, next.BaseType?.TypeHandle.Value ?? 0) && next.IsCollectible) global::System.Runtime.InteropServices.GCHandle.Alloc(next);");
        sb.AppendLine($"{indent}    }}");
        sb.AppendLine($"{indent}}}");
    }

    /// <summary>The getter of such a class: the only object of it that everybody shares, or a list.</summary>
    private string? TableGetter(Type owner, PropertyInfo p)
        => TableOf(owner, out _) is null ? null : p.PropertyType == owner ? "{ get; } = new();" : TableCall(owner, p.Name, [], p.PropertyType) is { } body ? $"{{ get {body} }}" : null;

    private string? TableMethod(Type owner, MethodInfo m)
        => TableOf(owner, out _) is null ? null : TableCall(owner, _table.Members.GetValueOrDefault(AbiBinder.KeyOf(owner, m.Name, m.GetParameters())) ?? m.Name, m.GetParameters(), m.ReturnType, m.Name);

    private string? TableCall(Type owner, string member, ParameterInfo[] given, Type returned, string? called = null)
    {
        var functions = TableOf(owner, out var prefix)!;
        if (!functions.TryGetValue(AbiModel.Snake(member), out var parameters)) return null;
        // An overload that takes a number the function has no parameter for is another member.
        if (given.Any(p => p.ParameterType.IsPrimitive && parameters.All(own => own.Name != p.Name))) return null;
        // What asks for the type by an argument of its own is written with the function that takes it.
        if (given.Length == 0 && parameters.Any(static p => p.Name == "type_")) return null;
        string? type = null, one = null, room = null;
        foreach (var p in given)
        {
            if (type is null && parameters.Any(static p => p.Name == "type_")) type = p.ParameterType.FullName == "System.Type" ? Esc(p.Name!) : Esc(p.Name!) + ".GetType()";
            else one = Esc(p.Name!);
        }
        var passed = new List<string>();
        foreach (var (name, kind) in parameters)
        {
            if (kind == "*mut i32") room = name;
            else if (name is not ("length" or "capacity"))
                passed.Add(name == prefix ? "_number" : name == "type_" ? $"{type}.TypeHandle.Value" : name == "owner" ? $"{one}.OwnerType.TypeHandle.Value"
                    : given.Any(p => p.Name == name) ? Esc(name) : $"{one}.{Pascal(name)}");
        }
        if (room != null) passed.Add("room");
        var checks = string.Concat(given.Where(static p => !p.ParameterType.IsValueType).Select(p => $" global::System.ArgumentNullException.ThrowIfNull({Esc(p.Name!)});"));
        var call = $"global::FerroUI.Avalonia.Interop.FerroImports.{Pascal(prefix)}{Pascal(AbiModel.Snake(member))}({string.Join(", ", passed)})";
        var item = room != null && returned.GenericTypeArguments is [{ IsValueType: false } of] ? FormatType(of) : "global::Avalonia.AvaloniaProperty";
        // A table that asks for the classes of a type has a function for them.
        if (room != null)
            return $"{{{checks} var room = new int[64]; int count; while ((count = {call}) < 0 || count > room.Length) {(type is null || !functions.ContainsKey("type") ? "" : $"if (count < 0) Introduce({type}); else ")}room = new int[count]; return global::System.Array.ConvertAll(room[..count], {item}.OfNumber); }}";
        if (returned.FullName == "System.Void") return $"{{{checks} {(StatusOf(owner, member) ? $"global::FerroUI.Avalonia.Interop.FerroNative.Check({call})" : call)}; }}";
        var answer = $"int answer; while ((answer = {call}) == int.MinValue) Introduce({type}); if (answer < 0) global::FerroUI.Avalonia.Interop.FerroNative.Check(answer);";
        if (returned.FullName == "System.Boolean") return $"{{{checks} {answer} return answer != 0; }}";
        var cast = returned.FullName == "Avalonia.AvaloniaProperty" ? "" : $"({FormatType(returned)})";
        var none = called!.StartsWith("Get", StringComparison.Ordinal) ? $"throw new global::System.ArgumentException($\"Property '{{{one}.Name}}' not registered on '{{{type}}}'\")" : "null";
        var self = parameters.Any(static p => p.Name == "owner") ? $" if ({one}.OwnerType == {type}) return {one};" : "";
        return $"{{{checks}{self} {answer} return answer == 0 ? {none} : {cast}{item}.OfNumber(answer); }}";
    }

    /// <summary>Whether the function of a member gives a status, which is checked.</summary>
    private bool StatusOf(Type owner, string member)
        => Regex.IsMatch(File.ReadAllText(Path.Combine(Library, _table.Tables[owner.FullName!])), $@"_{AbiModel.Snake(member)}\([^)]*\) -> FerroStatus");
}
