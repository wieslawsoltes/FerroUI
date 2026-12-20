using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Text.RegularExpressions;

namespace FerroUI.Avalonia.Generator;

/// <summary>Fills the members of the classes of elements that the emitter leaves without a body, with calls of the C ABI. What is virtual
/// stays as it is: FerroUI calls it, through the hooks of the bridge. So does what <c>bind.json</c> names under <c>idle</c>.</summary>
internal static partial class ElementBinder
{
    private const BindingFlags Own = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly;
    private const string Flush = "global::FerroUI.Avalonia.Interop.FerroSharedRing.FlushIfPending(); ";

    public static string Fill(string code, Assembly assembly, AbiBinder binder, AbiModel model, Func<Type, string> format, IReadOnlySet<string> idle)
    {
        var lines = code.Split('\n');
        var types = assembly.GetTypes().Where(t => !t.IsNested && t.IsPublic && !t.IsGenericType && binder.FormOf(t).Form == Form.Element).ToDictionary(static t => t.FullName!, StringComparer.Ordinal);
        string space = "";
        Type? type = null;
        for (int i = 0; i < lines.Length; i++)
        {
            var line = lines[i];
            if (line.StartsWith("namespace ", StringComparison.Ordinal)) space = line[10..].Trim();
            else if (ClassPattern().Match(line) is { Success: true } found) type = types.GetValueOrDefault($"{space}.{found.Groups[1].Value}");
            else if (line is "    }") type = null;
            else if (type != null && Idle().Match(line) is { Success: true } body && !line.Contains(" virtual ", StringComparison.Ordinal) && !line.Contains(" override ", StringComparison.Ordinal) && !line.Contains(" abstract ", StringComparison.Ordinal))
                lines[i] = Body(type, line, body, binder, model, format, idle) ?? line;
        }
        code = string.Join('\n', lines);
        // The structs the functions take by value have their names from the binder.
        foreach (var taken in types.Values.SelectMany(static t => t.GetMethods(Own)).SelectMany(static m => m.GetParameters()).Select(static p => p.ParameterType).Distinct()) binder.HasLayout(taken);
        return binder.Used.Count == 0 || code.Contains("using FerroAbi ", StringComparison.Ordinal) ? code : code.Replace("#pragma warning disable\n",
            $"#pragma warning disable\nusing FerroAbi = global::{ShimEmitter.AbiSpace(assembly.GetName().Name!)}.FerroAbi;\nusing FerroBound = global::FerroUI.Avalonia.Interop.FerroBound;\nusing GC = global::System.GC;\n");
    }

    private static string? Body(Type type, string line, Match idleBody, AbiBinder binder, AbiModel model, Func<Type, string> format, IReadOnlySet<string> idle)
    {
        var head = line[..idleBody.Index];
        var start = head.Replace("        ", "        unsafe ");
        if (head.EndsWith(')'))
        {
            var method = type.GetMethods(Own).FirstOrDefault(m => !m.IsGenericMethod && head.Contains($" {m.Name}(", StringComparison.Ordinal) && Takes(head, m, format));
            if (method is null || idle.Contains(AbiBinder.KeyOf(type, method.Name, method.GetParameters()))) return null;
            var called = binder.Method(type, method) ?? (method.GetParameters().Length == 0 ? List(type, method.Name, method.ReturnType, binder, model, format) : null);
            return called is null ? null : $"{start} {Flushed(called)}";
        }
        var property = type.GetProperties(Own).FirstOrDefault(p => head.EndsWith(" " + p.Name, StringComparison.Ordinal));
        if (property?.GetMethod is null || property.SetMethod is { } set && !set.IsAssembly && !set.IsPrivate || idle.Contains($"{type.FullName}.{property.Name}")) return null;
        var read = binder.Getter(type, property) ?? List(type, property.Name, property.PropertyType, binder, model, format);
        return read is null ? null : $"{start} {{ get {Flushed(read)} }}";
    }

    /// <summary>What .NET has sent before arrives before the call.</summary>
    private static string Flushed(string body) => body.StartsWith("{ ", StringComparison.Ordinal) ? "{ " + Flush + body[2..] : body;

    private static bool Takes(string head, MethodInfo m, Func<Type, string> format)
    {
        int from = head.IndexOf($" {m.Name}(", StringComparison.Ordinal) + m.Name.Length + 2;
        foreach (var p in m.GetParameters())
        {
            int at = head.IndexOf(format(p.ParameterType.IsByRef ? p.ParameterType.GetElementType()! : p.ParameterType) + " ", from, StringComparison.Ordinal);
            if (at < 0) return false;
            from = at + 1;
        }
var rest = head[from..];
        return m.GetParameters().Length == 0 ? head.EndsWith("()", StringComparison.Ordinal) : rest.Count(static c => c == ',') == Commas(rest);
    }

    /// <summary>The commas of a text that are inside the arguments of a generic type.</summary>
    private static int Commas(string text)
    {
        int depth = 0, inside = 0;
        foreach (var c in text)
        {
            if (c == '<') depth++;
            else if (c == '>') depth--;
            else if (c == ',' && depth > 0) inside++;
        }
        return inside;
    }

    /// <summary>A list of elements: FerroUI writes their handles.</summary>
    private static string? List(Type type, string name, Type returns, AbiBinder binder, AbiModel model, Func<Type, string> format)
    {
        if (!returns.IsConstructedGenericType || returns.GetGenericTypeDefinition().FullName is not ("System.Collections.Generic.IEnumerable`1" or "System.Collections.Generic.IReadOnlyList`1")) return null;
        var of = returns.GetGenericArguments()[0];
        if (binder.FormOf(of).Form != Form.Element) return null;
        var snake = AbiModel.Snake(name);
        var function = model.Members.GetValueOrDefault(binder.FormOf(type).Type!.Path)?.FirstOrDefault(i => i.Function != null && i.Receiver != null && i.Name == snake)?.Function;
        if (function is null || !model.Functions.TryGetValue(function, out var ps) || ps is not [{ Type: "FerroHandle" }, { Type: "FerroHandle*" }, { Type: "int64_t" }, { Type: "int64_t*" }]) return null;
        binder.Used.Add(function);
        return $"{{ long __count = 0; ulong[] __handles = []; while (true) {{ int __status; fixed (ulong* __buffer = __handles) __status = FerroAbi.{function}(FerroHandle, __buffer, __handles.Length, &__count); if (__count <= __handles.Length) {{ FerroAbi.Check(__status); break; }} __handles = new ulong[__count]; }} "
            + $"return global::System.Array.ConvertAll(__handles[..(int)__count], static __handle => FerroObjects.Take<{format(of)}>(__handle)!); }}";
    }

    [GeneratedRegex(@"^    public (?:abstract |sealed |unsafe )*partial class (\w+)")] private static partial Regex ClassPattern();
    [GeneratedRegex(@" (?:\{ return default!; \}|\{ \}|\{ get; \}|\{ get => default!; \}|\{ get => \[\]; \})\s*$")] private static partial Regex Idle();
}
