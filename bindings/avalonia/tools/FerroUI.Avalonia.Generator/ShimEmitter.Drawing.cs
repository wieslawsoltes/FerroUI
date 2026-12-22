using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Text;

namespace FerroUI.Avalonia.Generator;

/// <summary>What crosses as records and lists instead of a call for each: the calls of a drawing, and the parts of a text.</summary>
internal sealed partial class ShimEmitter
{
    private const string Media = "global::Avalonia.Media.NativeMedia";

    /// <summary>The class behind an abstract class whose calls are records in shared memory: each has the number of the call (<c>FerroDraw</c>, by the
    /// name of the method without <c>Core</c>), an object, a brush, a pen, and the numbers of the rest as they lie in memory.</summary>
    private void EmitRecorded(StringBuilder sb, Type t, string name, string indent)
    {
        // A class whose calls are records itself has them in its own methods (`Drawn`).
        if (t.Name == name) return;
        string inner = indent + "    ", key = $"{t.Namespace}.{name}::M:";
        if (t.IsInterface)
        {
            // Each is its number in FerroUI and the numbers of its parameters.
            sb.AppendLine($"{indent}internal sealed partial class {name} : {FormatType(t)}").AppendLine($"{indent}{{");
            foreach (var m in t.GetMethods())
                sb.AppendLine($"{inner}public {FormatType(m.ReturnType)} {Esc(m.Name)}({FormatParameters(m.GetParameters(), includeDefaults: false)}) => Add(global::Avalonia.Media.FerroFigure.{m.Name}, {string.Join(", ", m.GetParameters().SelectMany(static p => InNumbers(Esc(p.Name!), p.ParameterType)))});");
            // The other way: the figures FerroUI gives as numbers, for a context of an application too.
            sb.AppendLine($"{inner}internal static void Draw({FormatType(t)} to, global::System.ReadOnlySpan<double> numbers)").AppendLine($"{inner}{{").AppendLine($"{inner}    while (numbers.Length > 0)").AppendLine($"{inner}        switch ((global::Avalonia.Media.FerroFigure)(int)numbers[0])").AppendLine($"{inner}        {{");
            foreach (var m in t.GetMethods())
            {
                int at = 1;
                var given = m.GetParameters().Select(p => OfNumbers(p.ParameterType, ref at)).ToArray();
                sb.AppendLine($"{inner}            case global::Avalonia.Media.FerroFigure.{m.Name}: to.{Esc(m.Name)}({string.Join(", ", given)}); numbers = numbers[{at}..]; break;");
            }
            sb.AppendLine($"{inner}            default: throw new global::System.ArgumentException($\"{{numbers[0]}} is no figure.\");").AppendLine($"{inner}        }}").AppendLine($"{inner}}}");
            sb.AppendLine($"{indent}}}");
            return;
        }
        sb.AppendLine($"{indent}internal sealed unsafe partial class {name} : {FormatType(t)}").AppendLine($"{indent}{{");
        var open = t.GetMethods(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly).Where(static m => m is { IsVirtual: true, IsFinal: false } && (m.IsPublic || m.IsFamily)).ToArray();
        foreach (var m in open.Where(m => !_kernel.ExplicitMembers.Any(known => known.StartsWith($"{key}{m.Name}`", StringComparison.Ordinal))))
            // An overload that calls another one is left to the class.
            if (m.IsAbstract || !open.Any(other => other.Name == m.Name && other.GetParameters().Length > m.GetParameters().Length))
                sb.AppendLine($"{inner}{(m.IsPublic ? "public" : "protected")} override {FormatType(m.ReturnType)} {Esc(m.Name)}({FormatParameters(m.GetParameters(), includeDefaults: false)}) {Recorded(m)}");
        sb.AppendLine($"{indent}}}");
    }

    /// <summary>A call of a class whose calls are records (`recorded` with its own name): what it names lives until it is drawn, and a state it pushes is the next level.</summary>
    private string? Drawn(Type owner, MethodInfo m)
        => IsState(owner) ? m.Name == "Dispose" ? $"=> _context?.Pop(_level{(Ends(owner.DeclaringType!).Length > 0 ? ", _end" : "")});" : null
            : IsRecording(owner) && owner.IsAbstract ? Passed(owner, m)
            : _table.Recorded.GetValueOrDefault(owner.FullName ?? "") == owner.Name && m.IsPublic && (m.Name.StartsWith("Draw", StringComparison.Ordinal) || m.Name.StartsWith("Fill", StringComparison.Ordinal) || m.Name.StartsWith("Push", StringComparison.Ordinal))
            ? Recorded(m, isOperation: true) : null;

    private bool IsRecording(Type t) => t.IsClass && _table.Recorded.ContainsKey(t.FullName ?? "");

    /// <summary>Whether a value ends what a call of a context pushed.</summary>
    private bool IsState(Type t) => t is { IsValueType: true, IsEnum: false, DeclaringType: { } context } && IsVisible(t) && IsRecording(context);

    /// <summary>The calls of an abstract context that each end one kind of what it pushes.</summary>
    private static string[] Ends(Type context)
        => context.IsAbstract ? [.. context.GetMethods(BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly).Where(static m => m.IsAbstract && m.Name.StartsWith("Pop", StringComparison.Ordinal)).Select(static m => m.Name).Order(StringComparer.Ordinal)] : [];

    /// <summary>What a context has to end what it pushes in its order, and what the value has that ends it. FerroUI has the states themselves, and ends those that are left; .NET has how many
    /// there are, and of an abstract context which call ends one, by its place among <see cref="Ends"/>.</summary>
    private IEnumerable<string> States(Type t)
    {
        if (IsRecording(t))
        {
            var ends = Ends(t);
            yield return "private int _level;";
            yield return ends.Length == 0 ? $"private void Pop(int level) {{ {InOrder} Record(FerroDraw.Pop, 0, default, default); }}"
                : $"private void Pop(int level, int end) {{ if (_level < 0) return; {InOrder} switch (end) {{ {string.Concat(ends.Select(static (name, at) => $"case {at}: {name}(); break; "))}}} }}";
        }
        else if (IsState(t))
        {
            var (context, isMany) = (FormatType(t.DeclaringType!), Ends(t.DeclaringType!).Length > 0);
            yield return $"private readonly {context}? _context;";
            yield return $"private readonly int _level{(isMany ? ", _end" : "")};";
            yield return $"internal {Esc(t.Name)}({context} context, int level{(isMany ? ", int end" : "")}) => (_context, _level{(isMany ? ", _end" : "")}) = (context, level{(isMany ? ", end" : "")});";
        }
    }

    private const string InOrder = "if (level != _level) throw new global::System.InvalidOperationException(\"Wrong Push/Pop state order\"); _level--;";

    /// <summary>A public call of an abstract context: the one with <c>Core</c> that takes the same, and the next level for what is pushed. Whether there is anything to see is what FerroUI asks.</summary>
    private static string? Passed(Type owner, MethodInfo m)
    {
        if (m.Name == "Dispose") return "{ _level = -1; DisposeCore(); }";
        var ps = m.GetParameters();
        if (!m.IsPublic || owner.GetMethods(BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly).FirstOrDefault(one => one.Name == m.Name + "Core" && one.GetParameters().Select(static p => p.ParameterType).SequenceEqual(ps.Select(static p => p.ParameterType))) is not { } core) return null;
        var call = $"{core.Name}({string.Join(", ", ps.Select(static p => Esc(p.Name!)))});";
        return m.ReturnType.FullName == "System.Void" ? $"=> {call}" : $"{{ {call} return new(this, ++_level, {Array.IndexOf(Ends(owner), $"Pop{m.Name["Push".Length..]}Core")}); }}";
    }

    /// <summary>A call as a record, which keeps what it names. An operation (<paramref name="isOperation"/>) names only what does not change.</summary>
    private string Recorded(MethodInfo m, bool isOperation = false)
    {
        var call = m.Name.EndsWith("Core", StringComparison.Ordinal) ? m.Name[..^"Core".Length] : m.Name;
        if (call.StartsWith("Pop", StringComparison.Ordinal)) return "=> Record(FerroDraw.Pop, 0, default, default);";
        string known = "0", fill = "default", stroke = "default", check = "", otherwise = "";
        var (values, structs, inOrder) = (new List<string>(), new List<(Type Type, string Name)>(), new List<string>());
        foreach (var p in m.GetParameters())
        {
            var (name, type) = (Esc(p.Name!), p.ParameterType);
            if (type.FullName is "Avalonia.Media.IBrush" or "Avalonia.Media.IImmutableBrush") fill = $"{Media}.Paint({name}, Kept)";
            else if (type.FullName is "Avalonia.Media.IPen" or "Avalonia.Media.Immutable.ImmutablePen") stroke = $"{Media}.Stroke({name}, Kept)";
            else if (type.IsInterface && (type.Namespace == "Avalonia.Media" || _table.Backed.ContainsKey(type.FullName!)))
            {
                known = $"{Media}.Named({name}, Kept)";
                if (isOperation) check = $"global::System.ArgumentNullException.ThrowIfNull({name}); ";
            }
            else if (type.FullName is "System.Double" or "System.Single")
            {
                values.Add(name);
                inOrder.Add(name);
            }
            else if (Numbers(type) > 0)
            {
                structs.Add((type, name));
                inOrder.AddRange(InNumbers(name, type));
            }
            else if (Binder!.IsOwned(type) || IsAvaloniaObject(type))
            {
                // Shadows do not change; a text and glyphs give their handle to nobody else until they are drawn.
                known = type.IsValueType ? $"{Media}.Named({name}._ferro, Kept)" : IsAvaloniaObject(type) || isOperation ? $"{Media}.Named({name}, Kept)" : $"{name}._ferro.ForRecord(Kept)";
                if (m.IsPublic && !type.IsValueType) check = $"global::System.ArgumentNullException.ThrowIfNull({name}); ";
            }
            else if (type.IsValueType)
                foreach (var option in type.GetProperties(BindingFlags.Public | BindingFlags.Instance))
                    values.Add(option.PropertyType.IsEnum ? $"(int){name}.{option.Name}" : $"{name}.{option.Name} is {{ }} is{option.Name} ? is{option.Name} ? 1 : 0 : -1");
            // An implementation of the platform, which FerroUI has none of.
            else return "{ }";
        }
        if (!isOperation && !m.IsAbstract && known.StartsWith(Media, StringComparison.Ordinal))
        {
            // An object of an application draws itself.
            otherwise = $" else base.{Esc(m.Name)}({string.Join(", ", m.GetParameters().Select(p => Esc(p.Name!)))});";
            (check, known) = ($"if ({known} is not 0 and var known) ", "known");
        }
        var numbers = string.Concat(values.Select(static value => ", " + value));
        if (values.Count > 0 && structs.Count > 0) numbers = string.Concat(inOrder.Select(static value => ", " + value));
        else if (structs is [var one]) numbers = $", new global::System.ReadOnlySpan<double>(&{one.Name}, {Numbers(one.Type)})";
        else if (structs.Count > 1)
            numbers = $", global::System.Runtime.InteropServices.MemoryMarshal.Cast<{FormatType(structs[0].Type)}, double>([{string.Join(", ", structs.Select(static s => s.Name))}])";
        return $"{{ {check}Record(FerroDraw.{call}, {known}, {fill}, {stroke}{numbers});{otherwise}{(isOperation && m.ReturnType.FullName != "System.Void" ? " return new(this, ++_level);" : "")} }}";
    }

    /// <summary>The object of FerroUI for a value that is none of the property system: one of the class of its interface with the same properties.</summary>
    private void EmitTwins(StringBuilder sb, Type[] kinds, string indent)
    {
        if (kinds.Length == 0) return;
        string inner = indent + "    ";
        sb.AppendLine($"{indent}internal static partial class NativeMedia").AppendLine($"{indent}{{");
        sb.AppendLine($"{inner}private static global::Avalonia.AvaloniaObject Make(object value) => value switch").AppendLine($"{inner}{{");
        foreach (var t in kinds) sb.AppendLine($"{inner}    {FormatType(t)} v => {Twin(t, "v")},");
        sb.AppendLine($"{inner}    _ => null,").AppendLine($"{inner}}};").AppendLine($"{indent}}}");
    }

    private string Twin(Type t, string value)
    {
        var made = t.Assembly.GetType(_table.Twins[t.FullName!])!;
        var set = new List<string>();
        foreach (var p in t.GetInterfaces().Prepend(t).SelectMany(static own => own.GetProperties()))
            if (made.GetProperty(p.Name) is { SetMethod.IsPublic: true } own)
                set.Add($"{Esc(p.Name)} = " + (own.PropertyType.IsAssignableFrom(p.PropertyType) ? $"{value}.{Esc(p.Name)}"
                    : ItemOf(p.PropertyType) is { } item && _table.Twins.ContainsKey(item.FullName ?? "") ? $"[.. {value}.{Esc(p.Name)}.Select(static {value}{value} => {Twin(item, value + value)})]"
                    : $"[.. ({value}.{Esc(p.Name)} ?? [])]"));
        return $"new {FormatType(made)} {{ {string.Join(", ", set)} }}";
    }

    private static Type? ItemOf(Type list) => list.IsGenericType ? list.GetGenericArguments()[0] : null;

    private static IEnumerable<string> InNumbers(string value, Type type) => type switch
    {
        { FullName: "System.Boolean" } => [$"{value} ? 1 : 0"],
        { IsEnum: true } => [$"(int){value}"],
        { IsPrimitive: true } => [value],
        _ => type.GetFields(BindingFlags.NonPublic | BindingFlags.Instance).SelectMany(field => InNumbers($"{value}.{char.ToUpperInvariant(field.Name[1])}{field.Name[2..]}", field.FieldType)),
    };

    /// <summary>A parameter from the numbers <see cref="InNumbers"/> makes of it.</summary>
    private string OfNumbers(Type type, ref int at)
    {
        if (type.FullName == "System.Boolean") return $"numbers[{at++}] != 0";
        if (type.IsEnum) return $"({FormatType(type)})(int)numbers[{at++}]";
        if (type.IsPrimitive) return $"numbers[{at++}]";
        var parts = new List<string>();
        foreach (var field in type.GetFields(BindingFlags.NonPublic | BindingFlags.Instance)) parts.Add(OfNumbers(field.FieldType, ref at));
        return $"new({string.Join(", ", parts)})";
    }

    /// <summary>How many numbers a struct is that has nothing else, or 0.</summary>
    private static int Numbers(Type type)
    {
        if (!type.IsValueType || type.IsPrimitive || type.IsEnum) return 0;
        int all = 0;
        foreach (var field in type.GetFields(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance))
        {
            int own = field.FieldType.FullName == "System.Double" ? 1 : Numbers(field.FieldType);
            if (own == 0) return 0;
            all += own;
        }
        return all;
    }

    /// <summary>An enumerator of the parts of a text: FerroUI finds them all at once (<c>ferro_avalonia_text_breaks</c>), each as the numbers its constructor
    /// takes. The text of a part begins at the number before it.</summary>
    private bool EmitTextParts(StringBuilder sb, Type t, string indent)
    {
        if (!_table.TextParts.TryGetValue(t.FullName ?? "", out var kind) || t.GetMethod("MoveNext")?.GetParameters() is not [var result]) return false;
        var part = result.ParameterType.GetElementType()!;
        var takes = part.GetConstructors(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance).MaxBy(static c => c.GetParameters().Length)!.GetParameters();
        var (name, item, inner) = (Esc(t.Name), Esc(result.Name!), indent + "    ");
        var made = takes.Select((p, i) => p.ParameterType.Name switch
        {
            "Int32" => $"_parts[_next + {i}]",
            "Boolean" => $"_parts[_next + {i}] != 0",
            "Codepoint" => $"new((uint)_parts[_next + {i}])",
            _ => $"_text.Slice(_parts[_next + {i - 1}], _parts[_next + {i}])",
        });
        sb.AppendLine($"{indent}public unsafe ref partial struct {name}").AppendLine($"{indent}{{");
        sb.AppendLine($"{inner}{(t.GetField("_text") != null ? "public" : "private")} readonly global::System.ReadOnlySpan<char> _text; private readonly global::System.ReadOnlySpan<int> _parts; private int _next;");
        sb.AppendLine($"{inner}public {name}(global::System.ReadOnlySpan<char> text) {{ global::FerroUI.Avalonia.Interop.FerroSlice parts; fixed (char* first = text) global::FerroUI.Avalonia.Interop.FerroNative.Check(global::FerroUI.Avalonia.Interop.FerroImports.TextBreaks(first, text.Length, {kind}, &parts)); _text = text; _parts = parts.Take<int>(); _next = -{takes.Length}; }}");
        sb.AppendLine($"{inner}public bool MoveNext({FormatParameters([result])}) {{ if ((_next += {takes.Length}) >= _parts.Length) {{ {item} = default; return false; }} {item} = new({string.Join(", ", made)}); return true; }}");
        sb.AppendLine($"{indent}}}");
        EmittedMembers += 2;
        return true;
    }

    /// <summary>The factory the original has a source generator for: it makes one of the public classes of a kind by its name.</summary>
    private void EmitFactory(StringBuilder sb, Type t, string indent)
    {
        foreach (var m in t.GetMethods(BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.DeclaredOnly))
            if (m.Name.StartsWith("TryCreate", StringComparison.Ordinal) && m.Name.EndsWith("Instance", StringComparison.Ordinal) && m.GetParameters() is [{ ParameterType.FullName: "System.String" } name, { IsOut: true } made] && made.ParameterType.GetElementType() == t)
                sb.AppendLine($"{indent}private static bool {m.Name}(string {Esc(name.Name!)}, out {FormatType(t)} {Esc(made.Name!)}) {{ {Esc(made.Name!)} = {Esc(name.Name!)} switch {{ "
                    + string.Concat(t.Assembly.GetExportedTypes().Where(own => own.IsSubclassOf(t) && !own.IsAbstract && own.Namespace == t.Namespace && own.GetConstructor(Type.EmptyTypes) != null).OrderBy(static own => own.Name, StringComparer.Ordinal).Select(own => $"\"{own.Name}\" => new {FormatType(own)}(), "))
                    + $"_ => null }}; return {Esc(made.Name!)} != null; }}");
    }
}
